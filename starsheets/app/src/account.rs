//! Accounts (live editing step 2): signing in with a username and password kept on the
//! StarSheets server, the first-time setup of the owner's account, your avatar menu (name and
//! colour, password, people, sign out), the owner's list of people, and sign-up (people making
//! their own account, when the owner allows it).
//! No sign-in through other companies (docs/decisions.md).

use std::cell::RefCell;
use std::rc::Rc;

use egui::{Color32, RichText, Sense, Ui, vec2};
use serde_json::{Value as Json, json};
use wasm_bindgen::JsCast;

use crate::files::{Method, fetch};
use crate::house;
use crate::theme;

/// Colours people can pick (the same ones the server hands out).
const COLOURS: [starbase_design::Hex; 8] = starbase_design::people::PALETTE;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Me {
    pub username: String,
    pub name: String,
    pub colour: String,
    pub owner: bool,
    /// The server's version of the name/colour; sent back as `If-Match` when they are saved.
    pub version: String,
}

/// Who is signed in now (nobody: `None`), and the seconds their single sign-on session has left.
type Whoever = Option<(Me, Option<f64>)>;

thread_local! {
    static ME: RefCell<Option<Me>> = const { RefCell::new(None) };
    /// Set when a request came back "please sign in".
    /// The People dialog's link-preview checkbox as last drawn, for the test hook (None until drawn).
    static LINK_PREVIEW_SHOWN: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static SIGN_IN: RefCell<bool> = const { RefCell::new(false) };
    /// Set when a request came back "please sign in" for a single sign-on session that can be
    /// renewed at the provider without asking (files.rs `fetch`).
    static RENEW: RefCell<bool> = const { RefCell::new(false) };
    /// Set when the live connection keeps failing to reconnect: look whether the sign-in ended.
    static CHECK: RefCell<bool> = const { RefCell::new(false) };
    /// Card 424: a save waits for the page's person to sign in again (said each frame it does).
    static WAITS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A write was refused: somebody else is signed in now (files.rs `fetch`, live.rs).
    static OTHER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Drive or Photos holds picture edits or files a page start would lose (web.rs, each frame).
    static HOLDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How often the page's person came back without the page starting again.
    static CAME_BACK: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// A cell is being typed in (web.rs): not a moment to leave the page.
    static TYPING: RefCell<bool> = const { RefCell::new(false) };
    /// The signed-in account has a password (accounts made through single sign-on have none).
    static HAS_PASSWORD: RefCell<bool> = const { RefCell::new(true) };
    /// `?account=` was read (once per page).
    static ADDRESS_ASKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The page is on its way to the provider to renew the session.
    static LEAVING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The server said this tab may see Drive (signed in, or sign-in off). Until then nothing of
    /// Drive or a file is drawn: the sign-in page (index.html) is a page of its own.
    static APP_SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether Drive (or an open file) may be drawn: not before the server has said who is signed
/// in, and not while signed out (web.rs draws only the sign-in page and its dialogs then).
pub fn app_shown() -> bool {
    APP_SHOWN.with(std::cell::Cell::get)
}

/// The person signed in in this tab (None with sign-in off).
pub fn me() -> Option<Me> {
    ME.with(|m| m.borrow().clone())
}

/// A request needed sign-in: show the sign-in box.
pub fn ask_sign_in() {
    SIGN_IN.with(|s| *s.borrow_mut() = true);
}

/// Card 424: a save here waits for a sign-in (call it each frame it does): the account looks whether
/// the page's person is signed in again, in this tab or another, and counts it in [`came_back`].
pub fn wait_for_sign_in() {
    WAITS.with(|w| w.set(true));
}

/// A write was refused because the page is somebody else's: with nothing unsaved it is started again,
/// as the person who is signed in now.
pub fn somebody_else() {
    OTHER.with(|o| o.set(true));
}

/// See `Home::holds_work`.
pub fn set_holds_work(on: bool) {
    HOLDS.with(|h| h.set(on));
}

/// Whether starting the page again would lose something.
fn holds_unsaved() -> bool {
    crate::unload_guard::on() || HOLDS.with(std::cell::Cell::get)
}

/// Goes up each time the page's own person is signed in again: whatever waited sends itself once.
pub fn came_back() -> u32 {
    CAME_BACK.with(std::cell::Cell::get)
}

/// Opens one of the avatar menu's dialogs, as the menu does (the test hook: `account:profile`,
/// `account:password`, `account:people`).
pub fn request(ctx: &egui::Context, what: &str) -> Result<(), String> {
    if what == "avatar" {
        if me().is_none() {
            return Err("not signed in: no picture to change".into());
        }
        crate::avatar::open();
        ctx.request_repaint();
        return Ok(());
    }
    if !matches!(
        what,
        "profile"
            | "password"
            | "people"
            | "storage"
            | "backups"
            | "devices"
            | "refocus"
            | "settings"
            | "photos-settings"
            | "faces-settings"
            | "photos-scan"
            | "server-settings"
            | "twostep"
            | "security"
    ) {
        return Err(format!("no account dialog `{what}`"));
    }
    ctx.data_mut(|m| m.insert_temp(egui::Id::unique(REQUEST), what.to_string()));
    Ok(())
}

/// A request found the single sign-on session ended but renewable: renew it at a quiet moment.
pub fn renewal_needed() {
    RENEW.with(|r| *r.borrow_mut() = true);
}

/// The live connection can't get back in: check whether the sign-in has ended.
pub fn check_session() {
    CHECK.with(|c| *c.borrow_mut() = true);
}

/// Whether a cell is being typed in (set every frame by web.rs).
pub fn set_typing(on: bool) {
    TYPING.with(|t| *t.borrow_mut() = on);
}

/// Milliseconds since 1970 (the page's clock).
fn now_ms() -> f64 {
    js_sys::Date::now()
}

/// The session storage key that remembers a renewal was just started (so the page doesn't go
/// round in circles, and a renewal that failed before the session ended isn't shown as an
/// error).
const RENEWING: &str = "starsheets_renewing";

fn session_storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.session_storage().ok().flatten())
}

/// When a renewal was started from this tab (ms), if one was.
fn renewing_since() -> Option<f64> {
    session_storage().and_then(|s| s.get_item(RENEWING).ok().flatten()).and_then(|v| v.parse().ok())
}

/// `#rrggbb` → colour (the shared one, card "One shared app header").
pub use starbase_design::account::parse_colour;

/// Shown when a save was refused or a re-read found newer values (another device changed them).
const CHANGED_ELSEWHERE: &str = "Changed on another device";

/// For the test hook: how often the open tab was re-read on regaining focus, and saves refused (409).
#[derive(Clone, Default)]
struct SyncState {
    refreshes: u32,
    conflicts: u32,
}

thread_local! {
    static SYNC_STATE: RefCell<SyncState> = RefCell::new(SyncState::default());
}

/// The account menu's id (egui popup memory), so the test hook can open it and say if it's open.
fn menu_id() -> egui::Id {
    starbase_design::account::menu_id()
}

thread_local! {
    /// The account window showing (`dialog` in the test hook's snapshot): "security", "profile", ….
    static OPEN_DIALOG: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}

fn dialog_name(d: &Dialog) -> &'static str {
    match d {
        Dialog::None | Dialog::SignIn => "",
        Dialog::SignUp => "signup",
        Dialog::Setup => "setup",
        Dialog::Profile => "profile",
        Dialog::Password => "password",
        Dialog::People => "people",
        Dialog::Settings => "settings",
        Dialog::Devices => "devices",
        Dialog::TwoStep => "twostep",
        Dialog::Security => "security",
    }
}

/// A window on its own (`house::dialog`), or the same content as a section of "Sign-in and
/// security" (`section`): then a title with its icon instead of the window's title bar.
#[allow(clippy::too_many_arguments)]
fn in_frame<R>(
    ctx: &egui::Context,
    section: Option<&mut Ui>,
    id: &str,
    width: f32,
    title: &str,
    icon: &str,
    close: &mut bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    match section {
        Some(ui) => {
            ui.add_space(house::S);
            let look = theme::look();
            let r = starbase_design::ui::section_title_icon(ui, look, starbase_design::account::icon(look, icon), title);
            house::target(ui.ctx(), &format!("security:title:{icon}"), r.rect);
            ui.add_space(house::XS);
            body(ui)
        }
        None => house::dialog(ctx, id, width, title, Some(close), body),
    }
}

thread_local! {
    /// Test hook: what the waiting Reset Undo would put back (card 142 slice 3b), `null` = none.
    static RESET_UNDO_STATE: std::cell::RefCell<Json> = const { std::cell::RefCell::new(Json::Null) };
}

/// The test hook's `account` part of the snapshot: signed in or not, the sign-in page showing,
/// the account menu open, and where signing in goes on to.
pub fn test_state(ctx: &egui::Context) -> Json {
    let page = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("ss_signin_back"))
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
        .is_some_and(|e| e.style().get_property_value("display").is_ok_and(|v| v != "none" && !v.is_empty()));
    json!({
        "scheme": crate::appearance::test_state(),
        "reset_undo": RESET_UNDO_STATE.with(|c| c.borrow().clone()),
        "shown": app_shown(),
        "signedIn": me().is_some(),
        "user": me().map(|m| json!({ "username": m.username, "name": m.name })),
        "signInPage": page,
        "menuOpen": egui::Popup::is_id_open(ctx, menu_id()),
        "dialog": OPEN_DIALOG.with(std::cell::Cell::get),
        "avatar": crate::avatar::test_state(),
        "linkPreviewChecked": LINK_PREVIEW_SHOWN.with(std::cell::Cell::get),
        "folders": FOLDERS_STATE.with(|s| s.borrow().clone()),
        "photosLook": PHOTOS_LOOK_STATE.with(|s| s.borrow().clone()),
        "storageStored": storage_stored(),
        "storage": STORAGE_STATE.with(|s| s.borrow().clone()),
        "backupFolders": BACKUP_FOLDERS_STATE.with(|s| s.borrow().clone()),
        "backupNote": BACKUP_NOTE_STATE.with(|s| s.borrow().clone()),
        // Settings > Backups > Backups kept: `{shown: off|loading|none|list, count}` (card 211).
        "backupList": BACKUP_LIST_STATE.with(|s| s.borrow().clone()),
        "settingsSync": SYNC_STATE.with(|s| {
            let s = s.borrow();
            json!({ "refreshes": s.refreshes, "conflicts": s.conflicts, "meVersion": me().map(|m| m.version), "toast": house::toast_text() })
        }),
        "aiTags": crate::aitags::test_state(),
        // Settings > Photos "Scan for new photos now": `{said, running}` (card 127).
        "photosScan": ctx
            .data(|d| d.get_temp::<(String, bool, Option<f32>)>(egui::Id::unique(PHOTOS_SCAN_SAID)))
            .map(|(said, running, _)| json!({"said": said, "running": running})),
        "photosForget": PHOTOS_FORGET_STATE.with(|s| s.borrow().clone()),
        "settingsDialog": SETTINGS_DIALOG.with(|s| s.borrow().clone()),
        "next": crate::continueto::from_address(),
    })
}

/// Opens the account menu as clicking your avatar does (the test hook's `account:menu`).
pub fn open_menu(ctx: &egui::Context) -> Result<(), String> {
    if me().is_none() {
        return Err("not signed in: no account menu".into());
    }
    egui::Popup::open_id(ctx, menu_id());
    ctx.request_repaint();
    Ok(())
}

/// What the avatar menu asked for (in egui memory, picked up by `Account::logic`).
pub(crate) const FACES_SETTINGS_CHANGED: &str = "starbase_faces_settings_changed";
pub(crate) const LIBRARY_SETTINGS_CHANGED: &str = "starbase_library_settings_changed";
thread_local! {
    /// The Storage tab's "Stored on the server in …" line, for the test hook.
    static STORAGE_STORED: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// The test hook's copy of the Storage tab's "Stored on the server in …" line.
pub(crate) fn storage_stored() -> String {
    STORAGE_STORED.with(|s| s.borrow().clone())
}

/// "Stored on the server in <data folder name>/<user>": only the last part of the data folder.
fn stored_line(location: &str, username: &str) -> String {
    let folder = location.trim_end_matches('/').rsplit('/').next().filter(|f| !f.is_empty()).unwrap_or("the data folder");
    if username.is_empty() { format!("Stored on the server in {folder}") } else { format!("Stored on the server in {folder}/{username}") }
}

const PHOTOS_AVAILABLE: &str = "starbase_photos_available";
use crate::house::PHOTOS_SCAN_SAID;

fn browser_settings() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub(crate) fn photos_available() -> bool {
    browser_settings().and_then(|storage| storage.get_item(PHOTOS_AVAILABLE).ok().flatten()).as_deref() != Some("0")
}

const REQUEST: &str = "starsheets_account_request";

/// The avatars at the right of the title row: the other people in this file (left of Share),
/// drawn by `others_ui`, and yours with its menu (`me_ui`, at the far right).
/// The header's account button data (card "One shared app header": the header draws it).
pub fn header_me(ctx: &egui::Context) -> Option<(Me, Option<egui::TextureHandle>)> {
    let me = me()?;
    let pic = crate::avatar::picture(ctx, &me.username);
    Some((me, pic))
}

/// After the header drew the account button: right-click opens Settings, the pencil opens the
/// picture editor; the test hook's old name.
pub fn header_done(ctx: &egui::Context, out: &starbase_design::account::Out) {
    if let Some(r) = out.rect {
        house::target(ctx, "account:avatar", r);
    }
    if out.secondary {
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(REQUEST), "settings".to_string()));
    }
    if out.edit_picture {
        crate::avatar::open();
    }
    // A row of the shared menu: the same requests the dialogs always took.
    if let Some(action) = out.action {
        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(REQUEST), action.key().to_string()));
    }
}

/// The shared account button on its own, for the screens not yet on the shared header (Drive,
/// Kanban, Notes: they move to `header::two_line` in a later PR).
pub fn me_ui(ui: &mut Ui) {
    let Some((m, pic)) = header_me(ui.ctx()) else { return };
    let me = starbase_design::account::Me {
        name: &m.name,
        username: &m.username,
        colour: &m.colour,
        picture: pic,
        can_edit_picture: true,
        has_password: has_password(),
        owner: m.owner,
    };
    let mut targets = Vec::new();
    let out = starbase_design::account::button(ui, theme::look(), &me, &mut targets);
    for (name, rect) in &targets {
        house::target(ui.ctx(), name, *rect);
    }
    header_done(ui.ctx(), &out);
}

/// Whether this account has a password (the shared menu says "Change" or "Set a password…").
pub fn has_password() -> bool {
    HAS_PASSWORD.with(|p| *p.borrow())
}

/// `?account=<row>` in Drive's address (Docs and Slides send you here for the account menu's
/// dialogs, card 155): asked once, after sign-in is known.
fn address_request() -> Option<String> {
    let w = web_sys::window()?;
    let search = w.location().search().ok()?;
    let key = web_sys::UrlSearchParams::new_with_str(&search).ok()?.get("account")?;
    // Off the address again, so a reload does not open the dialog a second time.
    let left = web_sys::UrlSearchParams::new_with_str(&search).ok()?;
    left.delete("account");
    let rest = String::from(left.to_string());
    let path = w.location().pathname().ok()?;
    let to = if rest.is_empty() { path } else { format!("{path}?{rest}") };
    if let Ok(h) = w.history() {
        let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&to));
    }
    starbase_design::account::Action::from_key(&key).map(|a| a.key().to_string())
}

/// The other people with this file open.
pub fn others_ui(ui: &mut Ui) {
    let others = crate::live::others();
    for p in others.iter().rev().take(5) {
        crate::avatar::show(ui, &p.username, &p.name, &p.colour, 30.0).on_hover_text(format!("{} is here", p.name));
        ui.add_space(2.0);
    }
    if others.len() > 5 {
        ui.label(RichText::new(format!("+{}", others.len() - 5)).size(house::NOTE).color(theme::text_dim()))
            .on_hover_text(others[5..].iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join("\n"));
    }
}

enum Reply {
    /// Server folders (card 116, owner) and what to say; or this account's one-time notes (`true`).
    ServerFolders(Json, Option<String>, bool),
    /// Card 170: the server refused a Settings folder (400 with `inside`) or would take others
    /// off the list to save it (409 with `would_remove`).
    /// Card 170: the dry-run answer (check number, HTTP status, body) for the inline card.
    PathChecked(u64, u16, Json),
    /// A settings save was refused (409): another device changed them first. The answer holds what is there now (`current` = backups, `user` = account).
    Conflict(Json),
    /// The account details as the server has them now (read when the window regains focus).
    MeFresh(Option<Me>),
    Info {
        auth: bool,
        setup: bool,
        signup: bool,
        signup_code: bool,
        signed_in: bool,
        user: Option<Me>,
        /// Single sign-on (STARBASE_OIDC_*), when the server has it.
        sso: Option<Sso>,
    },
    /// Looked again whether this tab is still signed in (the live connection kept failing).
    Check {
        signed_in: bool,
        sso: Option<Sso>,
    },
    LinkPreview(bool),
    Signup {
        on: bool,
        code: String,
    },
    /// Signed in or out, or the password changed: start the page again.
    Reload,
    /// Signed in (a new account): go on to the link that was opened (`?next=`), else start the
    /// page again.
    SignedIn,
    /// Signed out: go to the identity provider's sign-out page (single sign-on), or reload.
    SignedOut(Option<String>),
    Saved(Me),
    /// Everyone, and (owner) whom each is linked to at the identity provider.
    People(Vec<Person>),
    /// Go to this address (the identity provider, to link an account).
    Go(String),
    Error(String),
    Done(String),
    /// Where files are kept now, and the folders that could be chosen (GET /api/storage).
    Storage(Json),
    /// The setup made the owner's account: now move to the folder picked, if any.
    SetUp,
    /// The server is restarting in its new folder: wait for it, then start the page again.
    Restarting,
    /// Backup settings and how the last one went (GET /api/backup).
    Backup(Json),
    FaceSettings(Json),
    /// AI tag settings, download and progress (GET/POST /api/photos/tags).
    TagSettings(Json),
    /// The answer to a WRITE to the AI tags (card 331 B8): same data as `TagSettings`, but it ends "busy".
    TagSettingsSaved(Json),
    LibraryRoots(Json),
    Paths(Json, Option<String>),
    PathFolders(String, String, Vec<String>),
    FaceSettingsChanged(Json),
    FaceModels,
    /// A Settings > Photos delete finished (card 147): "faces" or "tags".
    Forgot(&'static str),
    BackupEnabled(bool),
    SettingsSaved(String),
    /// The backups kept (GET /api/backup/list).
    BackupList(Vec<Json>),
    /// The backups list (or the people in it) couldn't be read: an error while backups are on,
    /// nothing at all while they are off (card 211).
    BackupListFailed(String),
    BackupPeopleFailed(String),
    /// Whose folders the backups hold (GET /api/backup/people).
    BackupPeople(Vec<Json>),
    BackupKey(String),
    /// What deleting a backup frees: its id and the size in words (card 212).
    BackupFrees(String, String),
    /// Settings saved, a backup started or a restore done: say so and look again.
    BackupDone(String),
    /// The desktop apps connected to an account (GET /api/devices).
    Devices(Vec<Json>),
    /// A desktop app was removed: say so and look again.
    DeviceGone(String),
    /// Whether two-step sign-in is on for you (GET /api/info).
    TwoStepState(bool),
    /// A new authenticator secret to scan (POST /api/me/2fa/start).
    TwoStepSetup(Json),
    /// Turned on: the backup codes, shown once.
    TwoStepCodes(Vec<String>),
}

impl Reply {
    /// Which answer this is, for the busy rule (`busyrule`): a match with no `_`, so a new Reply must be classified.
    fn answer(&self) -> crate::busyrule::Answer {
        use crate::busyrule::Answer as A;
        match self {
            Reply::ServerFolders(..) => A::ServerFolders,
            Reply::PathChecked(..) => A::PathChecked,
            Reply::Conflict(..) => A::Conflict,
            Reply::MeFresh(..) => A::MeFresh,
            Reply::Info { .. } => A::Info,
            Reply::Check { .. } => A::Check,
            Reply::LinkPreview(..) => A::LinkPreview,
            Reply::Signup { .. } => A::Signup,
            Reply::Reload => A::Reload,
            Reply::SignedIn => A::SignedIn,
            Reply::SignedOut(..) => A::SignedOut,
            Reply::Saved(..) => A::Saved,
            Reply::People(..) => A::People,
            Reply::Go(..) => A::Go,
            Reply::Error(..) => A::Error,
            Reply::Done(..) => A::Done,
            Reply::Storage(..) => A::Storage,
            Reply::SetUp => A::SetUp,
            Reply::Restarting => A::Restarting,
            Reply::Backup(..) => A::Backup,
            Reply::FaceSettings(..) => A::FaceSettings,
            Reply::TagSettings(..) => A::TagSettings,
            Reply::TagSettingsSaved(..) => A::TagSettingsSaved,
            Reply::LibraryRoots(..) => A::LibraryRoots,
            Reply::Paths(..) => A::Paths,
            Reply::PathFolders(..) => A::PathFolders,
            Reply::FaceSettingsChanged(..) => A::FaceSettingsChanged,
            Reply::FaceModels => A::FaceModels,
            Reply::Forgot(..) => A::Forgot,
            Reply::BackupEnabled(..) => A::BackupEnabled,
            Reply::SettingsSaved(..) => A::SettingsSaved,
            Reply::BackupList(..) => A::BackupList,
            Reply::BackupListFailed(..) => A::BackupListFailed,
            Reply::BackupPeopleFailed(..) => A::BackupPeopleFailed,
            Reply::BackupPeople(..) => A::BackupPeople,
            Reply::BackupKey(..) => A::BackupKey,
            Reply::BackupFrees(..) => A::BackupFrees,
            Reply::BackupDone(..) => A::BackupDone,
            Reply::Devices(..) => A::Devices,
            Reply::DeviceGone(..) => A::DeviceGone,
            Reply::TwoStepState(..) => A::TwoStepState,
            Reply::TwoStepSetup(..) => A::TwoStepSetup,
            Reply::TwoStepCodes(..) => A::TwoStepCodes,
        }
    }
}

/// What the server says about single sign-on (GET /api/info `sso`).
#[derive(Clone, Debug, Default)]
struct Sso {
    label: String,
    /// Only single sign-on (passwords only for owners).
    only: bool,
    /// Members of the provider's owner group can set up a new server with it.
    owner_group: bool,
    /// The signed-in account is linked to a sign-in at the provider.
    linked: bool,
    /// The signed-in account has a password (linking asks for it).
    password: bool,
    /// A session made through single sign-on has ended: renew it at the provider.
    renew: bool,
    /// Signed in through single sign-on in the last 10 minutes with the provider asking who it
    /// was: an account with no password may now set one or link another sign-in.
    fresh: bool,
    /// Seconds until this session (made through single sign-on) ends.
    expires_in: Option<f64>,
}

/// Someone in People (owner): their account, their single sign-on link as (what to show, the
/// raw ids for the tooltip), and whether they have a password.
#[derive(Clone, Debug)]
struct Person {
    me: Me,
    link: Option<(String, String)>,
    password: bool,
    two_step: bool,
}

fn sso_from(v: &Json) -> Option<Sso> {
    let o = v.as_object()?;
    Some(Sso {
        label: o.get("label").and_then(Json::as_str).unwrap_or("Sign in with SSO").to_string(),
        only: o.get("only").and_then(Json::as_bool).unwrap_or(false),
        owner_group: o.get("owner_group").and_then(Json::as_bool).unwrap_or(false),
        linked: o.get("linked").and_then(Json::as_bool).unwrap_or(false),
        password: o.get("password").and_then(Json::as_bool).unwrap_or(false),
        renew: o.get("renew").and_then(Json::as_bool).unwrap_or(false),
        fresh: o.get("fresh").and_then(Json::as_bool).unwrap_or(false),
        expires_in: o.get("expires_in").and_then(Json::as_f64),
    })
}

/// Goes back to the identity provider without asking (`prompt=none`) to renew a session made
/// through single sign-on (STARBASE_OIDC_SESSION_HOURS), coming back to this page (the same
/// file, which opens again from the server: callers make sure nothing is waiting to be saved).
fn renew_sso() {
    // Once: going again while the page is already on its way would restart the trip (and use up
    // the server's try limit).
    if LEAVING.with(|l| l.replace(true)) {
        return;
    }
    let Some(w) = web_sys::window() else { return };
    // Signed out with a link to go on to (`?next=`): come back there, not to this page.
    let here = crate::continueto::from_address()
        .unwrap_or_else(|| format!("{}{}", w.location().pathname().unwrap_or_default(), w.location().search().unwrap_or_default()));
    if let Some(s) = session_storage() {
        let _ = s.set_item(RENEWING, &now_ms().to_string());
    }
    crate::files::clear_unsaved_flag();
    let _ = w.location().set_href(&format!("api/oidc/login?silent=1&next={}", crate::files::enc(&here)));
}

/// The query parameter that opens an account window when the page loads: "Your profile"
/// after confirming who you are at the sign-in service, or Settings from Docs' File menu (shared
/// with the other apps: `starbase_design::drive`).
const AFTER_FRESH: &str = starbase_design::drive::ACCOUNT_PARAM;

/// Goes to the sign-in service to confirm who you are (`prompt=login`), back to this page with
/// "Your profile" open again: an account with no password may then set one or link a
/// different sign-in for 10 minutes.
fn go_fresh_login() {
    let Some(w) = web_sys::window() else { return };
    let here = starbase_design::drive::account_link(&here(), "profile");
    crate::files::clear_unsaved_flag();
    let _ = w.location().set_href(&format!("api/oidc/login?fresh=1&next={}", crate::files::enc(&here)));
}

/// Takes `ss_account=<window>` out of the address: the account window it asks for (`profile`,
/// `settings`), if any.
fn take_after_fresh() -> Option<&'static str> {
    let w = web_sys::window()?;
    let search = w.location().search().ok()?;
    let params = web_sys::UrlSearchParams::new_with_str(&search).ok()?;
    let asked = params.get(AFTER_FRESH)?;
    params.delete(AFTER_FRESH);
    let rest = String::from(params.to_string());
    let path = w.location().pathname().unwrap_or_default();
    if let Ok(h) = w.history() {
        let url = if rest.is_empty() { path } else { format!("{path}?{rest}") };
        let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&url));
    }
    starbase_design::drive::account_page(Some(&asked))
}

/// Whether the page came back from single sign-on with something to say (`?sso=`).
fn sso_message_waiting() -> bool {
    web_sys::window().and_then(|w| js_sys::Reflect::get(&w, &"__ssSsoMessage".into()).ok()).and_then(|v| v.as_string()).is_some_and(|m| !m.is_empty())
}

/// The people list (GET /api/users): each person, and for the owner whom they are linked to:
/// "ann@example.com at Keycloak" (what the provider called them at their last sign-in, and the
/// provider's name), with the raw ids (subject, issuer) for the tooltip.
fn people_from(v: Json) -> Reply {
    Reply::People(
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| {
                let sso = &p["sso"];
                let link = sso["subject"].as_str().map(|sub| {
                    let iss = sso["issuer"].as_str().unwrap_or("");
                    let provider = sso["provider"].as_str().filter(|s| !s.is_empty()).unwrap_or(iss);
                    let shown = match sso["who"].as_str().filter(|s| !s.is_empty()) {
                        Some(who) => format!("{who} at {provider}"),
                        None => format!("an account at {provider}"),
                    };
                    (shown, format!("Subject: {sub}\nIssuer: {iss}"))
                });
                let password = p["password"].as_bool().unwrap_or(true);
                let two_step = p["two_step"].as_bool().unwrap_or(false);
                me_from(p).map(|me| Person { me, link, password, two_step })
            })
            .collect(),
    )
}

/// Sends the browser to the server's single sign-on, coming back to this page.
fn go_sso_login() {
    let Some(w) = web_sys::window() else { return };
    let here = crate::continueto::from_address()
        .unwrap_or_else(|| format!("{}{}", w.location().pathname().unwrap_or_default(), w.location().search().unwrap_or_default()));
    crate::files::clear_unsaved_flag();
    let _ = w.location().set_href(&format!("api/oidc/login?next={}", crate::files::enc(&here)));
}

/// This page's address, to come back to after linking.
fn here() -> String {
    web_sys::window()
        .map_or_else(String::new, |w| format!("{}{}", w.location().pathname().unwrap_or_default(), w.location().search().unwrap_or_default()))
}

/// What happened at the last single sign-on (index.html reads `?sso=` from the address and
/// explains it), taken once.
fn sso_message() -> Option<String> {
    let w = web_sys::window()?;
    let v = js_sys::Reflect::get(&w, &"__ssSsoMessage".into()).ok()?.as_string().filter(|m| !m.is_empty())?;
    let _ = js_sys::Reflect::set(&w, &"__ssSsoMessage".into(), &"".into());
    Some(v)
}

#[derive(Default, PartialEq)]
enum Dialog {
    #[default]
    None,
    SignIn,
    SignUp,
    Setup,
    Profile,
    Password,
    People,
    Settings,
    Devices,
    TwoStep,
    /// "Sign-in and security": Password, Two-step sign-in and Your devices as sections of one
    /// window (card 215).
    Security,
}

/// The folder picker under Settings > Folders: which list, which entry (none = adding), and the
/// shared picker (card #71) whose places are "" = your own My files, otherwise the id of an
/// assigned folder.
/// Card 170: a folder chosen in the picker, waiting on the inline card for Save (frames S1, S2).
#[derive(Clone)]
struct PendingAdd {
    kind: &'static str,
    id: Option<String>,
    /// Server path, e.g. "ada/Pictures".
    path: String,
    /// What the card shows: "My files › Pictures".
    shown: String,
    /// Which check the answer must belong to.
    seq: u64,
    answer: Option<PathAnswer>,
}

/// The server's dry-run answer for a pending folder.
#[derive(Clone, Debug, PartialEq)]
enum PathAnswer {
    Fine,
    Refused(String),
    /// The warning text and how many folders come off.
    Warn(String, usize),
}

impl PathAnswer {
    /// Reads a dry-run reply: 2xx fine, 409 `would_remove` a warning, anything else refused.
    fn from_reply(status: u16, v: &Json, into: &str) -> PathAnswer {
        match v["would_remove"].as_array() {
            Some(list) if status == 409 => {
                let names: Vec<String> = list.iter().map(entry_name).collect();
                PathAnswer::Warn(removal_warning(&names, into), names.len())
            }
            _ if (200..300).contains(&status) => PathAnswer::Fine,
            _ => PathAnswer::Refused(v["error"].as_str().unwrap_or("This folder can't be added.").to_string()),
        }
    }
}

struct PathEditor {
    kind: &'static str,
    id: Option<String>,
    pick: crate::folderpick::FolderPick,
}

/// What the snackbar's Undo puts back after a Settings > Folders change: an added folder comes off
/// the list again (`id` None: found by `path`), a changed one gets its old `path` back.
#[derive(Clone, Debug, PartialEq)]
struct PathUndo {
    kind: &'static str,
    id: Option<String>,
    path: String,
    /// Card 170: folders the change took off the list (`{id, path, label, at}`); Undo puts them back.
    removed: Vec<Json>,
}

/// Shown in Settings > Folders and > Photos until the lists arrive.
const LOADING_FOLDERS: &str = "Loading folders…";

/// The list's key in `GET api/library-paths` for a list name in the URL ("photos-only" → "photos_only").
fn list_key(kind: &str) -> &'static str {
    match kind {
        "photos" => "photos",
        "photos-only" => "photos_only",
        _ => "drive",
    }
}

/// A list entry's name: its label, else its last folder.
fn entry_name(e: &Json) -> String {
    match e["label"].as_str().filter(|l| !l.is_empty()) {
        Some(label) => label.to_string(),
        None => crate::folderpick::short_name(e["path"].as_str().unwrap_or_default()).to_string(),
    }
}

/// Card 170 warning before Save: "Saving will remove “Music” from the list, because it's inside “media”."
/// Names up to 3 folders, then "and N more".
fn removal_warning(names: &[String], into: &str) -> String {
    let q = |n: &String| format!("\u{201c}{n}\u{201d}");
    let shown: Vec<String> = names.iter().take(3).map(q).collect();
    let list = match (shown.len(), names.len().saturating_sub(3)) {
        (_, more) if more > 0 => format!("{} and {more} more", shown.join(", ")),
        (1, _) => shown[0].clone(),
        _ => format!("{} and {}", shown[..shown.len() - 1].join(", "), shown[shown.len() - 1]),
    };
    let (verb, it) = if names.len() == 1 { ("it's", "Its") } else { ("they're", "Their") };
    format!("Saving will remove {list} from the list, because {verb} inside \u{201c}{into}\u{201d}. {it} files stay where they are.")
}

thread_local! {
    /// What the Folders tab shows, for the test hook.
    static FOLDERS_STATE: RefCell<Json> = const { RefCell::new(Json::Null) };
    /// Settings > Photos "Look for pictures in" and its lists (card 170), for the test hook.
    static PHOTOS_LOOK_STATE: RefCell<Json> = const { RefCell::new(Json::Null) };
    /// Settings > Photos delete dialogs (card 147): `{"ask": null|{"kind", "everyone"}, "said"}`.
    static PHOTOS_FORGET_STATE: RefCell<Json> = const { RefCell::new(Json::Null) };
    /// The test hook's view of Where files are kept / first-time setup: the folder chosen,
    /// "use" or "move", and the open picker's snapshot (null when closed).
    static STORAGE_STATE: std::cell::RefCell<Json> = const { std::cell::RefCell::new(Json::Null) };
    /// The test hook's view of Settings > Backups > Extra folders as last drawn: each folder's
    /// account, name, path, included and why (null until the tab has been shown).
    static BACKUP_NOTE_STATE: std::cell::RefCell<Json> = const { std::cell::RefCell::new(Json::Null) };
    /// (see above) the done message and error shown on the Backups tab, for the test hook.
    static BACKUP_FOLDERS_STATE: std::cell::RefCell<Json> = const { std::cell::RefCell::new(Json::Null) };
    /// What Settings > Backups > Backups kept shows, for the test hook (null until drawn).
    static BACKUP_LIST_STATE: std::cell::RefCell<Json> = const { std::cell::RefCell::new(Json::Null) };
}

#[derive(Default)]
pub struct Account {
    inbox: Rc<RefCell<Vec<Reply>>>,
    booted: bool,
    auth: bool,
    /// The server lets people make their own account (and whether that needs a code).
    signup: bool,
    signup_code: bool,
    sso: Option<Sso>,
    /// The owner's sign-up setting, as shown in People.
    signup_on: bool,
    server_signup_loaded: bool,
    server_preview_loaded: bool,
    signup_secret: String,
    link_preview_on: bool,
    dialog: Dialog,
    busy: bool,
    error: Option<String>,
    done: Option<String>,
    focused: bool,
    /// The HTML sign-in form (index.html) is showing.
    dom_sign_in: bool,
    // Form fields.
    code: String,
    username: String,
    name: String,
    password: String,
    password2: String,
    current: String,
    colour: String,
    people: Vec<Person>,
    remove_armed: Option<String>,
    /// Renewing a single sign-on session while the page stays open: when to renew before it
    /// ends (ms; None: not a single sign-on session, or a renewal before the end just failed),
    /// since when a renewal is waiting for a quiet moment, when the last input came, and when
    /// the sign-in was last checked for the live connection.
    renew_at: Option<f64>,
    renew_waiting: Option<f64>,
    last_input: f64,
    /// When the page last got a key or text (ms): the sign-in box waits for a pause (card 424).
    last_key: f64,
    /// The sign-in box now open has said that what is on the page is kept.
    box_kept: bool,
    last_check: f64,
    /// Card 424: when it was last asked who is signed in now, and the answer (username, name).
    last_who: f64,
    /// A refused write asked for that look, and it is not answered yet.
    other: bool,
    who_now: Rc<RefCell<Option<Whoever>>>,
    /// A renewal before the session ended didn't work (the provider wanted to ask something):
    /// no new try before it ends.
    renew_held: bool,
    /// Came back from confirming who you are: open "Your profile" once signed in.
    after_fresh: Option<&'static str>,
    /// Where files are kept (dialog and first-time setup): what the server said, the folder
    /// picked ("" = the top folder), whether to switch to StarSheets files already there, and
    /// when the restart began (waiting for the server to answer again).
    storage: Option<Json>,
    storage_pick: Option<String>,
    storage_use: bool,
    /// The shared folder picker (card #71) over Where files are kept / first-time setup.
    storage_picker: Option<crate::folderpick::FolderPick>,
    /// First-time setup: the setup code the folder list was last asked for with (the server
    /// lists folders only to someone with the code).
    storage_code: String,
    restarting: Option<f64>,
    polled: f64,
    /// Backups (owner): what the server said, the backups kept (None = loading, or not set up),
    /// the form (folder, daily on/off, hour), the recovery key when shown, a key typed to use
    /// backups made before, and the backup a "Restore" was clicked on once.
    settings_tab: usize,
    /// Choices made in the Settings window that wait for its Save (card 130): Cancel puts them back.
    draft: SettingsDraft,
    face_settings: Option<Json>,
    /// "Scan for new photos now" (card 127): runs here, so it works without Photos open.
    photos_scan: crate::home::PhotosScan,
    /// Settings was opened from Photos People's off page: scroll to Face recognition once it is drawn.
    scroll_faces: bool,
    tag_settings: Option<Json>,
    /// The open "Delete all face data / AI tags?" dialog: kind ("faces"/"tags") and "for everyone".
    forget_ask: Option<(&'static str, bool)>,
    forget_said: Option<String>,
    /// Settings > Folders: the lists, the assigned folders you may pick from, the open picker.
    paths: Option<Json>,
    /// The Folders lists were asked for since Settings opened (so "Loading folders…" can ask again if nothing was sent).
    paths_asked: std::cell::Cell<bool>,
    mounts: std::collections::BTreeMap<String, String>,
    path_editor: Option<PathEditor>,
    /// The row of Settings > Folders asking "Take … off this list?": (list, folder id).
    remove_ask: Option<(&'static str, String)>,
    /// Settings > Folders scrolling (card 116): where a jump link asked to go, each section's top
    /// (inside the scroll area, last frame), how far it is scrolled, and "scroll the open editor in".
    folders_jump: Option<f32>,
    folder_tops: [f32; 3],
    folders_offset: f32,
    folders_reveal: bool,
    /// Undo for the folder change on its way to the server, then for the snackbar showing it.
    undo_next: Option<PathUndo>,
    /// Card 170: further folder calls of one Undo, sent one after another.
    path_queue: std::collections::VecDeque<(Method, String, Option<Json>)>,
    /// Card 170: the inline "Add folder" card's folder, and the number of the latest check.
    pending: Option<PendingAdd>,
    check_seq: u64,
    path_undo: Option<PathUndo>,
    /// Card 142 slice 3b: what Undo puts back after "Reset my settings to the defaults" (this
    /// tab only, while its snackbar shows; review r1 M1/S1).
    reset_wait: starbase_design::scheme::ResetWait,
    /// Card 116: `GET api/server-folders` (owner), the folder to give again on Undo, notes for me.
    server_folders: Option<Json>,
    /// Card 118: the calls Undo makes (give a removed folder back to each person), the calls
    /// still to send (one change per request, in order), and the open people picker (folder path).
    server_undo: Option<Vec<crate::server_folders::Call>>,
    server_undo_next: Option<Vec<crate::server_folders::Call>>,
    server_queue: std::collections::VecDeque<crate::server_folders::Call>,
    server_picker: Option<(String, starbase_design::ui::people_picker::PeoplePicker)>,
    shared_notes: Vec<String>,
    backup: Option<Json>,
    backup_list: Option<Vec<Json>>,
    backup_to: String,
    backup_on: bool,
    backup_hour: usize,
    backup_key: Option<String>,
    backup_old_key: String,
    backup_has_old: bool,
    backup_armed: Option<String>,
    /// Card 212: the backup whose Delete was clicked (it asks first), and what deleting it frees
    /// (its id and size, from POST api/backup/frees).
    backup_delete_ask: Option<String>,
    backup_frees: Option<(String, String)>,
    /// The files that open the backup folder were deleted outside Starbase: offer to start again.
    backup_folder_damaged: bool,
    backup_fresh_ask: bool,
    backup_polled: f64,
    /// The next Reply::Backup is the answer to our own save: no "Changed on another device".
    backup_mine: bool,
    /// Whether the page had focus last frame (a change from false to true re-reads the open Settings tab).
    was_focused: bool,
    tags_polled: f64,
    /// Whose files a restore brings back (owner, sign-in on): the people the backups hold
    /// ({name, account}), and the choice (0 = your own, then each other person, then everyone).
    backup_people: Vec<Json>,
    backup_whose: usize,
    /// Your devices (or, for the owner from People, someone else's): whose ("" = your own), the
    /// list (None = loading) and the one a "Remove" was clicked on once.
    devices_of: String,
    devices: Option<Vec<Json>>,
    device_armed: Option<String>,
    /// Two-step sign-in dialog: on or off (None = loading), the secret being set up, backup codes just made.
    ts_on: Option<bool>,
    ts_setup: Option<Json>,
    ts_codes: Option<Vec<String>>,
}

fn me_from(v: &Json) -> Option<Me> {
    let u = v.as_object()?;
    let s = |k: &str| u.get(k).and_then(Json::as_str).unwrap_or("").to_string();
    starbase_design::ui::know_person(&s("username"), &s("colour"));
    Some(Me {
        username: s("username"),
        name: s("name"),
        colour: s("colour"),
        owner: u.get("owner").and_then(Json::as_bool).unwrap_or(false),
        version: s("version"),
    })
}

/// Sends a JSON request; `then` turns a good answer into a Reply, errors become Reply::Error.
fn call(
    inbox: &Rc<RefCell<Vec<Reply>>>,
    ctx: &egui::Context,
    method: Method,
    url: &str,
    body: Option<Json>,
    then: impl FnOnce(Json) -> Reply + 'static,
) {
    call_if(inbox, ctx, method, url, body, None, then);
}

/// `call` for a settings save: `if_match` is the version the values were read at. When the server
/// says 409 (changed on another device) the reply is `Reply::Conflict` with what is there now.
fn call_if(
    inbox: &Rc<RefCell<Vec<Reply>>>,
    ctx: &egui::Context,
    method: Method,
    url: &str,
    body: Option<Json>,
    if_match: Option<String>,
    then: impl FnOnce(Json) -> Reply + 'static,
) {
    call_with(inbox, ctx, method, url, body, if_match, then, Reply::Error);
}

/// `call_if` whose failure becomes `failed(message)` instead of `Reply::Error` (e.g. a quiet ask).
#[allow(clippy::too_many_arguments)]
fn call_with(
    inbox: &Rc<RefCell<Vec<Reply>>>,
    ctx: &egui::Context,
    method: Method,
    url: &str,
    body: Option<Json>,
    if_match: Option<String>,
    then: impl FnOnce(Json) -> Reply + 'static,
    failed: impl FnOnce(String) -> Reply + 'static,
) {
    let (inbox, ctx, url) = (inbox.clone(), ctx.clone(), url.to_string());
    wasm_bindgen_futures::spawn_local(async move {
        let body = body.map(|b| serde_json::to_vec(&b).unwrap_or_default());
        let reply = match fetch(method, &url, body, if_match).await {
            Ok((s, _, bytes)) => {
                let v: Json = serde_json::from_slice(&bytes).unwrap_or_default();
                if s == 409 && (v["current"].is_object() || v["user"].is_object()) {
                    Reply::Conflict(v)
                } else if s < 400 {
                    then(v)
                } else {
                    failed(crate::home::said(&v, s))
                }
            }
            Err(e) => failed(e),
        };
        inbox.borrow_mut().push(reply);
        ctx.request_repaint();
    });
}

/// What Settings > Backups > Backups kept shows while backups are off and none can be listed.
const BACKUPS_OFF: &str = "Backups are off.";
/// How the server's message for a backup folder whose opening files were deleted starts (card 212).
const BACKUP_FOLDER_DAMAGED: &str = "The backup folder is damaged";
/// Under the backups list (card 212).
const BACKUP_DELETE_NOTE: &str =
    "To remove a backup, use Delete here, not a file browser: backups share pieces, so deleting files by hand can damage other backups.";

/// The line over the list when backups lost pieces to files deleted outside Starbase.
fn backups_damaged_line(n: usize) -> Option<String> {
    let what = match n {
        0 => return None,
        1 => "1 backup can't".to_string(),
        n => format!("{n} backups can't"),
    };
    Some(format!("Some backup files were deleted outside Starbase. {what} be fully restored (marked below). The next backup puts back what it can."))
}
/// The line above the list while backups are off (restore keeps working).
const BACKUPS_OFF_RESTORE: &str = "Existing backups can still be restored.";

/// What the backups list shows (card 211): `off` (backups off and none to list, or still asking),
/// `off-list` (off, but backups are there to restore), `loading`, `none` or `list`.
fn backup_list_shown(enabled: bool, list: Option<&[Json]>) -> &'static str {
    match (enabled, list) {
        (false, Some([_, ..])) => "off-list",
        (false, _) => "off",
        (true, None) => "loading",
        (true, Some([])) => "none",
        (true, Some(_)) => "list",
    }
}

/// A list that couldn't be read: the server's (plain) message while backups are on; while they
/// are off, no backups and no error at all (card 211).
fn backup_list_failed(enabled: bool, e: String) -> Result<Vec<Json>, String> {
    if enabled { Err(e) } else { Ok(Vec::new()) }
}

/// How long ago, in words ("just now", "5 minutes ago", "3 days ago").
fn ago(secs: f64) -> String {
    let s = secs.max(0.0);
    let (n, unit) = if s < 120.0 {
        return "just now".into();
    } else if s < 7200.0 {
        ((s / 60.0) as u64, "minute")
    } else if s < 172_800.0 {
        ((s / 3600.0) as u64, "hour")
    } else {
        ((s / 86_400.0) as u64, "day")
    };
    format!("{n} {unit}s ago")
}

fn link_preview_reply(v: Json) -> Reply {
    Reply::LinkPreview(v["on"].as_bool().unwrap_or(false))
}

fn signup_reply(v: Json) -> Reply {
    Reply::Signup { on: v["on"].as_bool().unwrap_or(false), code: v["code"].as_str().unwrap_or("").to_string() }
}

fn reload() {
    crate::files::clear_unsaved_flag();
    if let Some(w) = web_sys::window() {
        let _ = w.location().reload();
    }
}

thread_local! {
    /// Size and place of the Settings dialog, for the test hook (`account.settingsDialog`).
    static SETTINGS_DIALOG: std::cell::RefCell<Json> = const { std::cell::RefCell::new(Json::Null) };
    /// The Settings dialog's box last frame: the Undo snackbar sits on its bottom edge (card 116).
    static SETTINGS_RECT: std::cell::Cell<Option<egui::Rect>> = const { std::cell::Cell::new(None) };
    /// The Settings window's Save was pressed this frame (card 130): the close sends the waiting choices.
    static SETTINGS_SAVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// What waits for Save, for the test hook (`settingsDialog.waiting`).
    static SETTINGS_WAITING: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Choices made in the Settings window that wait for its Save (card 130). Each keeps what to put back on Cancel.
#[derive(Default)]
struct SettingsDraft {
    /// The colour scheme before the first pick (the pick shows at once as a preview).
    scheme: Option<starbase_design::scheme::Scheme>,
    /// "Only on this computer" before the first change (card 142 slice 3b).
    only_here: Option<bool>,
    /// What Save sends to the account: only a scheme picked while the switch is off (review r1 S2).
    scheme_send: starbase_design::scheme::SchemeDraft,
    /// Sign-up switch and code before the first change.
    signup: Option<(bool, String)>,
    /// Link previews switch before the first change.
    preview: Option<bool>,
    /// Face recognition as picked (only while it differs from the server).
    faces: Option<bool>,
    /// AI tags fields picked: "on", "model", "describe".
    tags: serde_json::Map<String, Json>,
}

impl SettingsDraft {
    /// Names of what waits for Save, in tab order (test hook).
    fn waiting(&self) -> Vec<&'static str> {
        let mut w = Vec::new();
        if self.scheme.is_some() {
            w.push("appearance");
        }
        if self.faces.is_some() {
            w.push("faces");
        }
        for k in ["on", "model", "describe"] {
            if self.tags.contains_key(k) {
                w.push(match k {
                    "on" => "tags",
                    "model" => "tags-model",
                    _ => "tags-describe",
                });
            }
        }
        if self.signup.is_some() {
            w.push("signup");
        }
        if self.preview.is_some() {
            w.push("link-preview");
        }
        w
    }
}

/// The AI tags state as shown: the server's, with the choices waiting for Save laid over it.
fn overlay_tags(state: &Json, draft: &serde_json::Map<String, Json>) -> Json {
    let mut v = state.clone();
    if let Some(on) = draft.get("on") {
        v["on"] = on.clone();
    }
    if let Some(m) = draft.get("model") {
        v["model"] = m.clone();
        v["model_chosen"] = json!(true);
    }
    if let Some(d) = draft.get("describe") {
        v["describe"]["on"] = d.clone();
    }
    v
}

/// The room a Settings tab's scroll area has under the title and tabs.
fn settings_room(ctx: &egui::Context) -> f32 {
    starbase_design::ui::settings_room(ctx.content_rect().height())
}

/// A Settings tab's one scroll area (card 205): the shared dialog scroll bar, its rect for the test hook.
fn settings_scroll<R>(ui: &mut Ui, area: egui::ScrollArea, body: impl FnOnce(&mut Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
    let out = starbase_design::ui::dialog_scroll(ui, area, body);
    house::target(ui.ctx(), "settings:scroll", out.inner_rect);
    out
}

fn settings_labels(owner: bool) -> &'static [&'static str] {
    if owner { &["Appearance", "Photos", "Folders", "Backups"] } else { &["Appearance", "Photos", "Folders"] }
}

fn settings_dialog<R>(ctx: &egui::Context, close: &mut bool, body: impl FnOnce(&mut Ui) -> R) -> R {
    let screen = ctx.content_rect();
    // While it shows, keys are the dialog's, not the grid's (input.rs).
    crate::input::note_modal(ctx);
    // The ONE Settings window every app shares (card 130): same size and place, Cancel / Save at the bottom.
    // The title and tabs stay put; each tab scrolls its own content in ONE scroll area (`settings_scroll`).
    let out = starbase_design::ui::settings_window(ctx, theme::look(), "starbase_settings", true, |ui| {
        house::form_style(ui);
        body(ui)
    });
    // Nothing changes until Save (card 130): Save sends the waiting choices, Cancel and the close cross put them back.
    if out.act.save {
        *close = true;
        SETTINGS_SAVE.with(|c| c.set(true));
    } else if out.act.close || out.act.cancel {
        *close = true;
    }
    for (name, r) in &out.targets {
        house::target(ctx, name, *r);
    }
    let r = out.rect;
    SETTINGS_RECT.with(|c| c.set(Some(r)));
    SETTINGS_DIALOG.with(|s| {
        *s.borrow_mut() = json!({
            "width": r.width(),
            "height": r.height(),
            "centreOffset": [r.center().x - screen.center().x, (r.center().y + 20.0) - screen.center().y],
            // Card 205: the scroll handle colour drawn in this look ([r, g, b]).
            "scrollHandle": &starbase_design::ui::dialog_scroll_handle(theme::drive_dark()).to_array()[..3],
            // Card 130: the app's own tabs shown after the divider (e.g. "This spreadsheet").
            "appTabs": starbase_design::ui::settings_app_tabs(ctx),
            // Card 130: choices that wait for Save ("appearance", "faces", "tags", "signup", "link-preview", ...).
            "waiting": SETTINGS_WAITING.with(|w| w.borrow().clone()),
        })
    });
    out.inner
}

impl Account {
    pub fn logic(&mut self, ctx: &egui::Context) {
        if !self.booted {
            self.booted = true;
            self.after_fresh = take_after_fresh();
            // The sign-in form (index.html) goes on to this after signing in.
            if let Some(w) = web_sys::window() {
                let next = crate::continueto::from_address().map_or(wasm_bindgen::JsValue::NULL, |n| n.into());
                let _ = js_sys::Reflect::set(&w, &"__ssNext".into(), &next);
            }
            self.last_input = now_ms();
            call(&self.inbox, ctx, Method::Get, "api/info", None, |v| Reply::Info {
                auth: v["auth"].as_bool().unwrap_or(false),
                setup: v["setup"].as_bool().unwrap_or(false),
                signup: v["signup"].as_bool().unwrap_or(false),
                signup_code: v["signup_code"].as_bool().unwrap_or(false),
                signed_in: v["signed_in"].as_bool().unwrap_or(true),
                user: me_from(&v["user"]),
                sso: sso_from(&v["sso"]),
            });
        }
        self.photos_scan.tick(ctx, &crate::store::Backend::default());
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        // A tab switched back to counts as focus coming back (the window keeps its focus when only the tab changes).
        let shown = web_sys::window()
            .map(|w| {
                let k = wasm_bindgen::JsValue::from_str("__ssShown");
                let on = js_sys::Reflect::get(&w, &k).map(|v| v.is_truthy()).unwrap_or(false);
                if on {
                    let _ = js_sys::Reflect::set(&w, &k, &wasm_bindgen::JsValue::FALSE);
                }
                on
            })
            .unwrap_or(false);
        if (focused && !self.was_focused) || shown {
            self.refocus(ctx);
        }
        self.was_focused = focused;
        let replies: Vec<Reply> = std::mem::take(&mut *self.inbox.borrow_mut());
        for r in replies {
            self.busy = crate::busyrule::after_reply(self.busy, crate::busyrule::is_background(r.answer()));
            match r {
                Reply::Conflict(v) => {
                    SYNC_STATE.with(|s| s.borrow_mut().conflicts += 1);
                    if v["current"].is_object() {
                        self.backup_mine = false;
                        self.fill_backup_form(&v["current"]);
                        self.backup = Some(v["current"].clone());
                    } else if let Some(me) = me_from(&v["user"]) {
                        self.name = me.name.clone();
                        self.colour = me.colour.clone();
                        ME.with(|m| *m.borrow_mut() = Some(me));
                    }
                    self.error = None;
                    self.done = None;
                    house::toast(ctx, CHANGED_ELSEWHERE);
                }
                Reply::MeFresh(fresh) => {
                    if let (Some(fresh), Some(old)) = (fresh, me())
                        && fresh.version != old.version
                    {
                        if self.dialog == Dialog::Profile {
                            self.name = fresh.name.clone();
                            self.colour = fresh.colour.clone();
                            house::toast(ctx, CHANGED_ELSEWHERE);
                        }
                        ME.with(|m| *m.borrow_mut() = Some(fresh));
                    }
                }
                Reply::Info { auth, setup, signup, signup_code, signed_in, user, sso } => {
                    self.auth = auth;
                    self.signup = signup;
                    self.signup_code = signup_code;
                    self.sso = sso;
                    ME.with(|m| *m.borrow_mut() = user);
                    if !auth || signed_in {
                        // Signed in already: go straight to `?next=` (a path on this server, without a `next=` of its own, so it can't go round in circles), else just drop it.
                        if auth
                            && signed_in
                            && let Some(next) = crate::continueto::from_address().filter(|n| !crate::continueto::loops(n))
                            && let Some(w) = web_sys::window()
                        {
                            let _ = w.location().replace(&next);
                            return;
                        }
                        APP_SHOWN.with(|s| s.set(true));
                        crate::continueto::forget();
                    }
                    HAS_PASSWORD.with(|p| *p.borrow_mut() = self.sso.as_ref().is_none_or(|s| s.password || !signed_in));
                    // Back from a renewal started before the session ended: if the provider
                    // couldn't do it without asking, the session simply carries on until it
                    // ends (then the sign-in box says so); no error now, and no new try.
                    let renewed = renewing_since().is_some_and(|t| now_ms() - t < 180_000.0);
                    if let Some(s) = session_storage() {
                        let _ = s.remove_item(RENEWING);
                    }
                    self.renew_at = None;
                    if auth && signed_in && renewed && sso_message().is_some() {
                        log::warn!("single sign-on: renewing before the session ended didn't work; it lasts until it ends");
                        self.renew_held = true;
                    } else {
                        self.plan_renewal(signed_in);
                    }
                    // Back from linking an account at the provider: say how it went.
                    if auth
                        && signed_in
                        && let Some(why) = sso_message()
                    {
                        self.open(Dialog::Profile);
                        self.error = Some(why);
                    }
                    // Back from confirming who you are: "Your profile" again.
                    // Or Settings, asked for by another app (Docs: File › Settings).
                    if auth
                        && signed_in
                        && let Some(page) = self.after_fresh.take()
                    {
                        if page == "profile" {
                            self.open(Dialog::Profile);
                        } else {
                            let _ = request(ctx, page);
                        }
                    }
                    // A session made through single sign-on has ended: renew it at the provider
                    // (unless that just failed: then the sign-in box says so).
                    if auth && !signed_in && !setup && self.sso.as_ref().is_some_and(|s| s.renew) && !sso_message_waiting() {
                        renew_sso();
                        return;
                    }
                    if auth && !signed_in {
                        self.open(if setup { Dialog::Setup } else { Dialog::SignIn });
                        if setup {
                            self.load_storage(ctx);
                        }
                    }
                }
                Reply::Check { signed_in, sso } => {
                    if signed_in {
                        // Still signed in (the server or the network was away): carry on.
                        self.sso = sso.or(self.sso.take());
                        self.plan_renewal(true);
                    } else if sso.as_ref().is_some_and(|s| s.renew) {
                        renewal_needed();
                    } else if self.auth {
                        ask_sign_in();
                    }
                }
                Reply::Reload => reload(),
                Reply::SignedIn => match crate::continueto::from_address() {
                    Some(next) => {
                        if let Some(w) = web_sys::window() {
                            crate::files::clear_unsaved_flag();
                            let _ = w.location().replace(&next);
                        }
                    }
                    None => reload(),
                },
                Reply::SignedOut(to) => {
                    // This browser's copy of the account's settings goes first (card 142).
                    starbase_design::settings_sync::forget();
                    match (to, web_sys::window()) {
                        (Some(url), Some(w)) => {
                            crate::files::clear_unsaved_flag();
                            let _ = w.location().set_href(&url);
                        }
                        _ => reload(),
                    }
                }
                Reply::Saved(me) => {
                    ME.with(|m| *m.borrow_mut() = Some(me));
                    self.dialog = Dialog::None;
                }
                Reply::People(p) => self.people = p,
                Reply::Go(url) => {
                    if let Some(w) = web_sys::window() {
                        crate::files::clear_unsaved_flag();
                        let _ = w.location().set_href(&url);
                    }
                }
                Reply::Storage(v) => {
                    self.storage_pick.get_or_insert_with(|| v["current"].as_str().unwrap_or("").to_string());
                    self.storage = Some(v);
                }
                Reply::SetUp => match self.storage_pick.clone().filter(|p| !p.is_empty()) {
                    Some(folder) => call(&self.inbox, ctx, Method::Post, "api/storage", Some(json!({ "folder": folder, "mode": "move" })), |v| {
                        if v["restarting"].as_bool().unwrap_or(false) { Reply::Restarting } else { Reply::Reload }
                    }),
                    None => reload(),
                },
                Reply::Backup(v) => {
                    let was_running = self.backup.as_ref().is_some_and(|b| b["running"].as_bool().unwrap_or(false));
                    let first = self.backup.is_none();
                    let mine = std::mem::take(&mut self.backup_mine);
                    let changed = !first && v["version"] != self.backup.as_ref().map_or(Json::Null, |b| b["version"].clone());
                    if changed && !mine {
                        house::toast(ctx, CHANGED_ELSEWHERE);
                    }
                    if first || changed {
                        self.fill_backup_form(&v);
                    }
                    let set_up = v["set_up"].as_bool().unwrap_or(false);
                    let finished = was_running && !v["running"].as_bool().unwrap_or(false);
                    // Switched on or off: ask again (while off the list is asked quietly, card 211).
                    let enabled = v["enabled"].as_bool().unwrap_or(true);
                    let switched = !first && self.backup.as_ref().is_some_and(|b| b["enabled"].as_bool().unwrap_or(true) != enabled);
                    self.backup = Some(v);
                    if finished {
                        // The line at the top now says how it went.
                        self.done = None;
                    }
                    if set_up && (first || finished || switched) {
                        self.ask_backup_list(ctx);
                    }
                }
                Reply::FaceSettings(v) => self.face_settings = Some(v),
                Reply::TagSettings(v) | Reply::TagSettingsSaved(v) => self.tag_settings = Some(v),
                Reply::Forgot(kind) => {
                    self.busy = false;
                    let said = if kind == "faces" { "Face data deleted" } else { "AI tags deleted" };
                    house::snackbar(ctx, said, None);
                    self.forget_said = Some(said.to_string());
                    call(&self.inbox, ctx, Method::Get, "api/photos/faces", None, Reply::FaceSettings);
                    call(&self.inbox, ctx, Method::Get, "api/photos/tags", None, Reply::TagSettings);
                    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(FACES_SETTINGS_CHANGED), true));
                }
                Reply::LibraryRoots(value) => {
                    self.mounts = serde_json::from_value(value["mounts"].clone()).unwrap_or_default();
                    // Card 116: a picker opened before the list arrived (e.g. just after the owner's
                    // Add) offers the new folders too, not only My files.
                    let places = self.mount_places();
                    if let Some(editor) = &mut self.path_editor {
                        editor.pick.set_places(places);
                    }
                }
                Reply::PathChecked(seq, status, v) => {
                    if let Some(p) = self.pending.as_mut().filter(|p| p.seq == seq) {
                        let into = crate::folderpick::short_name(&p.path).to_string();
                        p.answer = Some(PathAnswer::from_reply(status, &v, &into));
                    }
                }
                Reply::Paths(value, said) if !self.path_queue.is_empty() => {
                    self.paths = Some(value);
                    if let Some((method, url, body)) = self.path_queue.pop_front() {
                        self.busy = true;
                        call(&self.inbox, ctx, method, &url, body, move |value| Reply::Paths(value, said));
                    }
                }
                Reply::Paths(value, said) => {
                    let removed = value["removed"].as_array().cloned().unwrap_or_default();
                    self.paths = Some(value);
                    if let Some(said) = said {
                        self.path_editor = None;
                        self.pending = None;
                        self.remove_ask = None;
                        self.path_undo = self.undo_next.take().map(|mut u| {
                            u.removed = removed;
                            u
                        });
                        house::snackbar(ctx, &said, self.path_undo.is_some().then_some("Undo"));
                        ctx.data_mut(|data| data.insert_temp(egui::Id::unique(LIBRARY_SETTINGS_CHANGED), true));
                    }
                }
                Reply::ServerFolders(value, said, notes) => {
                    if notes {
                        self.shared_notes = serde_json::from_value(value["folders"].clone()).unwrap_or_default();
                    } else {
                        self.server_folders = Some(value);
                        self.busy = false;
                        if let Some(next) = self.server_queue.pop_front() {
                            // More changes from the same click: send the next, say it once at the end.
                            self.send_server(ctx, next, said.unwrap_or_default());
                        } else if let Some(said) = said {
                            self.server_undo = self.server_undo_next.take();
                            house::snackbar(ctx, &said, self.server_undo.is_some().then_some("Undo"));
                            // The account's own lists see the new folder at once.
                            self.load_paths(ctx);
                        }
                    }
                }
                Reply::PathFolders(root, at, children) => {
                    if let Some(editor) = self.path_editor.as_mut() {
                        let folders = children.into_iter().map(crate::folderpick::Folder::named).collect();
                        editor.pick.set_folders(&root, &at, folders);
                    }
                }
                Reply::FaceSettingsChanged(v) => {
                    self.face_settings = Some(v);
                    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(FACES_SETTINGS_CHANGED), true));
                }
                Reply::FaceModels => call(&self.inbox, ctx, Method::Get, "api/photos/faces", None, Reply::FaceSettings),
                Reply::BackupEnabled(enabled) => {
                    if let Some(v) = &mut self.backup {
                        v["enabled"] = json!(enabled);
                    }
                    self.backup_mine = true;
                    call(&self.inbox, ctx, Method::Get, "api/backup", None, Reply::Backup);
                    self.done = Some(if enabled { "Backups enabled." } else { "Backups turned off." }.into());
                }
                Reply::BackupList(l) => {
                    self.backup_folder_damaged = false;
                    self.backup_list = Some(l);
                }
                Reply::BackupFrees(id, size) => self.backup_frees = Some((id, size)),
                Reply::BackupListFailed(e) => {
                    self.backup_folder_damaged = e.starts_with(BACKUP_FOLDER_DAMAGED);
                    let enabled = self.backup.as_ref().is_none_or(|b| b["enabled"].as_bool().unwrap_or(true));
                    match backup_list_failed(enabled, e) {
                        Ok(none) => self.backup_list = Some(none),
                        Err(e) => self.error = Some(e),
                    }
                }
                Reply::BackupPeopleFailed(e) => {
                    let enabled = self.backup.as_ref().is_none_or(|b| b["enabled"].as_bool().unwrap_or(true));
                    if let Err(e) = backup_list_failed(enabled, e) {
                        self.error = Some(e);
                    }
                }
                Reply::BackupPeople(p) => self.backup_people = p,
                Reply::BackupKey(k) => self.backup_key = Some(k),
                Reply::BackupDone(msg) => {
                    self.backup_mine = true;
                    self.done = Some(msg);
                    self.error = None;
                    self.backup_old_key.clear();
                    self.backup_has_old = false;
                    call(&self.inbox, ctx, Method::Get, "api/backup", None, Reply::Backup);
                    self.ask_backup_list(ctx);
                }
                Reply::Restarting => {
                    self.dialog = Dialog::None;
                    self.restarting = Some(ctx.input(|i| i.time));
                }
                Reply::LinkPreview(on) => {
                    self.link_preview_on = on;
                    self.server_preview_loaded = true;
                }
                Reply::SettingsSaved(message) => self.done = Some(message),
                Reply::Signup { on, code } => {
                    self.signup_on = on;
                    self.server_signup_loaded = true;
                    self.signup_secret = code;
                }
                Reply::Devices(list) => self.devices = Some(list),
                Reply::TwoStepState(on) => {
                    self.ts_on = Some(on);
                    self.ts_setup = None;
                    self.code.clear();
                }
                Reply::TwoStepSetup(v) => self.ts_setup = Some(v),
                Reply::TwoStepCodes(c) => {
                    self.ts_on = Some(true);
                    self.ts_setup = None;
                    self.ts_codes = Some(c);
                    self.code.clear();
                }
                Reply::DeviceGone(msg) => {
                    self.done = Some(msg);
                    self.error = None;
                    self.load_devices(ctx);
                }
                Reply::Error(e) => {
                    self.error = Some(e);
                    self.server_queue.clear();
                    // A failed save must not leave a switch (Backups > Extra folders) in the new position.
                    if self.backup.is_some() {
                        call(&self.inbox, ctx, Method::Get, "api/backup", None, Reply::Backup);
                    }
                }
                Reply::Done(msg) => {
                    self.done = Some(msg);
                    self.error = None;
                    self.name.clear();
                    self.username.clear();
                    self.password.clear();
                    call(&self.inbox, ctx, Method::Get, "api/users", None, people_from);
                }
            }
        }
        if me().is_some()
            && !ADDRESS_ASKED.with(|a| a.replace(true))
            && let Some(key) = address_request()
        {
            ctx.data_mut(|m| m.insert_temp(egui::Id::unique(REQUEST), key));
        }
        if let Some(req) = ctx.data_mut(|m| m.remove_temp::<String>(egui::Id::unique(REQUEST))) {
            match req.as_str() {
                "refocus" => self.refocus(ctx),
                "profile" => self.open(Dialog::Profile),
                "password" => self.open(Dialog::Password),
                "twostep" => {
                    self.open(Dialog::TwoStep);
                    self.ts_on = None;
                    self.ts_setup = None;
                    self.ts_codes = None;
                    self.code.clear();
                    call(&self.inbox, ctx, Method::Get, "api/info", None, |v| Reply::TwoStepState(v["two_step"].as_bool().unwrap_or(false)));
                }
                // Photos People's empty page (card 182 frame 7.3): start a scan, no dialog.
                "photos-scan" => {
                    self.photos_scan.start(ctx, &crate::store::Backend::default());
                    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(PHOTOS_SCAN_SAID), ("Looking for new photos…".to_string(), true, None::<f32>)));
                }
                "settings" | "photos-settings" | "faces-settings" | "folders" | "backups" | "server-settings" | "storage" => {
                    // The draft is empty after Save/Cancel; it is kept when the window comes back from the app tab.
                    self.open(Dialog::Settings);
                    // People's off page (frame 7.4): Settings → Photos scrolled to Face recognition.
                    self.scroll_faces = req == "faces-settings";
                    let owner = me().is_some_and(|m| m.owner);
                    self.settings_tab = match req.as_str() {
                        "photos-settings" | "faces-settings" => 1,
                        "folders" => 2,
                        "backups" if owner => 3,
                        // The Server and Storage tabs became sections of Folders (card 116).
                        "server-settings" | "storage" if owner => 2,
                        _ => 0,
                    };
                    self.face_settings = None;
                    call(&self.inbox, ctx, Method::Get, "api/photos/faces", None, Reply::FaceSettings);
                    self.tag_settings = None;
                    call(&self.inbox, ctx, Method::Get, "api/photos/tags", None, Reply::TagSettings);
                    self.paths = None;
                    self.paths_asked.set(false);
                    self.path_editor = None;
                    if self.settings_tab == 2 {
                        self.load_paths(ctx);
                    }
                    self.backup = None;
                    self.backup_list = None;
                    self.backup_key = None;
                    self.backup_armed = None;
                    self.backup_people.clear();
                    self.backup_whose = 0;
                    if owner {
                        call(&self.inbox, ctx, Method::Get, "api/backup", None, Reply::Backup);
                        self.load_owner_tab(ctx);
                    }
                }
                "security" => {
                    self.open(Dialog::Security);
                    self.ts_on = None;
                    self.ts_setup = None;
                    self.ts_codes = None;
                    self.code.clear();
                    call(&self.inbox, ctx, Method::Get, "api/info", None, |v| Reply::TwoStepState(v["two_step"].as_bool().unwrap_or(false)));
                    self.devices_of.clear();
                    self.load_devices(ctx);
                }
                "devices" => {
                    self.open(Dialog::Devices);
                    self.devices_of.clear();
                    self.load_devices(ctx);
                }
                "people" => {
                    self.open(Dialog::People);
                    call(&self.inbox, ctx, Method::Get, "api/users", None, people_from);
                }
                "signout" => call(&self.inbox, ctx, Method::Post, "api/logout", None, |v| {
                    Reply::SignedOut(v["logout_url"].as_str().filter(|u| u.starts_with("https://") || u.starts_with("http://")).map(str::to_string))
                }),
                "sso-unlink" => call(&self.inbox, ctx, Method::Post, "api/oidc/unlink", None, |_| Reply::Reload),
                _ => {}
            }
        }
        self.signed_in_again(ctx);
        self.renew_in_background(ctx);
        let leaving = LEAVING.with(|l| l.get());
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_) | egui::Event::Key { .. } | egui::Event::Ime(_)))) {
            self.last_key = now_ms();
        }
        if SIGN_IN.with(|s| *s.borrow()) && !crate::signin_again::box_may_open(now_ms(), self.last_key) {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        } else if SIGN_IN.with(|s| std::mem::take(&mut *s.borrow_mut())) && !leaving && !matches!(self.dialog, Dialog::Setup | Dialog::SignUp) {
            self.open(Dialog::SignIn);
        }
    }

    /// Card 424: while the sign-in box covers the page, or a save waits for a sign-in, looks every few
    /// seconds (and at once after the box's own form) who is signed in now, and does what
    /// `signin_again` says. A failed or missing answer changes nothing: it is asked again.
    fn signed_in_again(&mut self, ctx: &egui::Context) {
        const EVERY_MS: f64 = 5000.0;
        let waits = WAITS.with(|w| w.replace(false));
        let refused = OTHER.with(|o| o.replace(false));
        self.other |= refused;
        let Some(w) = web_sys::window() else { return };
        let Some(page) = starbase_design::page_person::current().filter(|_| waits || self.other || self.dom_sign_in) else {
            // An answer nobody waits for any more is not kept for the next question.
            *self.who_now.borrow_mut() = None;
            return;
        };
        let form = js_sys::Reflect::get(&w, &"__ssBack".into()).is_ok_and(|v| v.is_truthy());
        let _ = js_sys::Reflect::set(&w, &"__ssBack".into(), &false.into());
        if form || refused || now_ms() - self.last_who > EVERY_MS {
            self.last_who = now_ms();
            let (out, ctx) = (self.who_now.clone(), ctx.clone());
            wasm_bindgen_futures::spawn_local(async move {
                if let Ok((200, _, bytes)) = fetch(Method::Get, "api/info", None, None).await {
                    let v: Json = serde_json::from_slice(&bytes).unwrap_or_default();
                    let left = sso_from(&v["sso"]).and_then(|s| s.expires_in);
                    *out.borrow_mut() = Some(me_from(&v["user"]).filter(|_| v["signed_in"] == true).map(|m| (m, left)));
                    ctx.request_repaint();
                }
            });
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(1000));
        let Some(now) = self.who_now.borrow_mut().take() else { return };
        self.other = false;
        use crate::signin_again::{Asked, Next, next};
        let asked = match (self.dom_sign_in, waits) {
            (true, _) => Asked::Box { kept: self.box_kept },
            (false, true) => Asked::Save,
            (false, false) => Asked::Refusal,
        };
        let page_name = me().filter(|m| m.username == page).map_or_else(|| page.clone(), |m| m.name);
        let who = now.as_ref().map(|(m, _)| (m.username.as_str(), m.name.as_str()));
        match next(Some((&page, &page_name)), who, waits || holds_unsaved(), asked) {
            Next::GoOn => {
                if let Some((me, left)) = now {
                    ME.with(|m| *m.borrow_mut() = Some(me));
                    if let Some(s) = &mut self.sso {
                        s.expires_in = left;
                    }
                }
                if self.dialog == Dialog::SignIn {
                    self.dialog = Dialog::None;
                }
                SIGN_IN.with(|s| *s.borrow_mut() = false);
                RENEW.with(|r| *r.borrow_mut() = false);
                self.plan_renewal(true);
                CAME_BACK.with(|c| c.set(c.get().wrapping_add(1)));
                ctx.request_repaint();
            }
            // Without the box, the app that waits says it itself.
            Next::Say(words) if self.dom_sign_in => self.box_keeps(true, Some((&words, &page))),
            Next::Reload => reload(),
            Next::Say(_) | Next::Wait => {}
        }
    }

    /// Tells the sign-in box (index.html) whether it covers unsaved text (it then says the text is
    /// kept, and signing in there does not start the page again), and why it stays: the words, and
    /// the username to sign in as.
    fn box_keeps(&self, on: bool, say: Option<(&str, &str)>) {
        let Some(w) = web_sys::window() else { return };
        if let Some(f) = js_sys::Reflect::get(&w, &"__ssSignInKeeps".into()).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok()) {
            let kept = if on { crate::signin_again::KEPT } else { "" };
            let _ = f.call3(&w, &kept.into(), &say.map_or("", |s| s.0).into(), &say.map_or("", |s| s.1).into());
        }
    }

    /// When to renew a single sign-on session before it ends: RENEW_LEAD before (or now, if it
    /// ends sooner than that). Not for a password session, nor after a renewal that didn't work.
    fn plan_renewal(&mut self, signed_in: bool) {
        /// How long before the end a renewal is tried (it then waits for a quiet moment).
        const RENEW_LEAD: f64 = 600.0;
        self.renew_at = match self.sso.as_ref().and_then(|s| s.expires_in) {
            Some(left) if signed_in && !self.renew_held => Some(now_ms() + (left - RENEW_LEAD).max(0.0) * 1000.0),
            _ => None,
        };
    }

    /// Renews a single sign-on session while the page stays open: shortly before it ends, or
    /// when a request found it ended (files.rs `fetch`, or the live connection can't get back
    /// in). It goes to the provider without asking and comes back to the same page, so it waits
    /// for a quiet moment: nothing waiting to be saved or on its way, no cell or text field being
    /// typed in, no dialog open, and no input for a few seconds. If changes can't be saved for a minute
    /// because the session has ended, the sign-in box is shown instead (as before).
    fn renew_in_background(&mut self, ctx: &egui::Context) {
        let now = now_ms();
        if ctx.input(|i| !i.events.is_empty() || i.pointer.any_down()) {
            self.last_input = now;
        }
        // The live connection can't get back in: is the sign-in still good?
        if CHECK.with(|c| std::mem::take(&mut *c.borrow_mut())) && self.auth && now - self.last_check > 20_000.0 {
            self.last_check = now;
            call(&self.inbox, ctx, Method::Get, "api/info", None, |v| Reply::Check {
                signed_in: v["signed_in"].as_bool().unwrap_or(true),
                sso: sso_from(&v["sso"]),
            });
        }
        let ended = RENEW.with(|r| *r.borrow());
        let due = self.renew_at.is_some_and(|t| now >= t);
        if !ended && !due {
            self.renew_waiting = None;
            if let Some(t) = self.renew_at {
                ctx.request_repaint_after(std::time::Duration::from_millis((t - now).clamp(1000.0, 3_600_000.0) as u64));
            }
            return;
        }
        if ended {
            // Ended: the sign-in box isn't needed (yet).
            SIGN_IN.with(|s| *s.borrow_mut() = false);
        }
        let since = *self.renew_waiting.get_or_insert(now);
        let unsaved =
            web_sys::window().and_then(|w| js_sys::Reflect::get(&w, &"__ssUnsaved".into()).ok()).is_some_and(|v| v.is_truthy()) || holds_unsaved();
        let typing = TYPING.with(|t| *t.borrow());
        // Any text field with focus (share, rename, new folder ...) or any dialog open: the
        // renewal leaves the page, so what was typed there would be lost.
        let busy = ctx.memory(|m| m.focused().is_some() || m.top_modal_layer().is_some());
        let quiet = !unsaved
            && !busy
            && !crate::files::writes_in_flight()
            && !typing
            && self.dialog == Dialog::None
            && !self.dom_sign_in
            && now - self.last_input > 4000.0
            && !ctx.input(|i| i.pointer.any_down());
        if quiet {
            RENEW.with(|r| *r.borrow_mut() = false);
            self.renew_at = None;
            renew_sso();
            return;
        }
        if ended && unsaved && now - since > 60_000.0 {
            // Changes can't be saved while the session has ended, and they would be lost by
            // leaving the page now: say so with the sign-in box, as before.
            RENEW.with(|r| *r.borrow_mut() = false);
            self.renew_waiting = None;
            self.open(Dialog::SignIn);
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(1000));
    }

    /// Puts what the server holds (GET api/backup) into the Backups form.
    /// Asks for the backups kept (and, for the owner, whose folders are in them). While backups are
    /// off a failure is quiet: the panel just says they're off (card 211).
    fn ask_backup_list(&self, ctx: &egui::Context) {
        call_with(
            &self.inbox,
            ctx,
            Method::Get,
            "api/backup/list",
            None,
            None,
            |v| Reply::BackupList(v.as_array().cloned().unwrap_or_default()),
            Reply::BackupListFailed,
        );
        if self.auth {
            call_with(
                &self.inbox,
                ctx,
                Method::Get,
                "api/backup/people",
                None,
                None,
                |v| Reply::BackupPeople(v.as_array().cloned().unwrap_or_default()),
                Reply::BackupPeopleFailed,
            );
        }
    }

    fn fill_backup_form(&mut self, v: &Json) {
        self.backup_to = v["to"].as_str().filter(|t| !t.is_empty()).or(v["suggest"].as_str()).unwrap_or("").to_string();
        self.backup_on = v["on"].as_bool().unwrap_or(true) || !v["set_up"].as_bool().unwrap_or(false);
        self.backup_hour = v["hour"].as_u64().unwrap_or(3).min(23) as usize;
    }

    /// The page has focus again (or was shown again): read the open Settings tab afresh, so a
    /// window left open on this laptop shows what another laptop changed. Backups and "Your name
    /// and colour" are the tabs with values that live on the server.
    fn refocus(&mut self, ctx: &egui::Context) {
        SYNC_STATE.with(|s| s.borrow_mut().refreshes += 1);
        match self.dialog {
            Dialog::Settings if self.settings_tab == 3 && self.backup.is_some() => {
                call(&self.inbox, ctx, Method::Get, "api/backup", None, Reply::Backup);
            }
            Dialog::Profile => call(&self.inbox, ctx, Method::Get, "api/info", None, |v| Reply::MeFresh(me_from(&v["user"]))),
            _ => {}
        }
    }

    fn open(&mut self, d: Dialog) {
        if self.dialog == d {
            return;
        }
        self.dialog = d;
        self.error = None;
        self.done = None;
        self.focused = false;
        self.password.clear();
        self.password2.clear();
        self.current.clear();
        self.remove_armed = None;
        self.device_armed = None;
        // Your own name only in "Your profile": People's "Their name" shares the field.
        match me().filter(|_| self.dialog == Dialog::Profile) {
            Some(me) => {
                self.name = me.name;
                self.colour = me.colour;
            }
            None if self.dialog == Dialog::People => {
                self.name.clear();
                self.username.clear();
            }
            None => {}
        }
    }

    fn field(ui: &mut Ui, text: &mut String, hint: &str, password: bool) -> egui::Response {
        if password { house::password_box(ui, hint, text, hint) } else { house::text_box(ui, hint, text, hint) }
    }

    fn messages(&self, ui: &mut Ui) {
        if let Some(e) = &self.error {
            ui.label(RichText::new(e).size(house::NOTE).color(house::ERROR));
        }
        if let Some(d) = &self.done {
            ui.label(RichText::new(d).size(house::NOTE).color(house::GREEN));
        }
    }

    /// Focuses the first box once (grabbing it every frame swallows Enter).
    fn first(&mut self, r: &egui::Response) {
        if !self.focused {
            r.request_focus();
            self.focused = true;
        }
    }

    fn enter(ui: &Ui, r: &egui::Response) -> bool {
        (r.lost_focus() || r.has_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter))
    }

    pub fn ui(&mut self, ctx: &egui::Context) {
        // Card 130: the app's Settings tab handed the window back to one of the account's tabs.
        let owner = me().is_some_and(|m| m.owner);
        if let Some(label) = starbase_design::ui::take_settings_request(ctx, settings_labels(owner)) {
            let tab = settings_labels(owner).iter().position(|l| *l == label).unwrap_or(0);
            let req = ["settings", "photos-settings", "folders", "backups"][tab].to_string();
            ctx.data_mut(|m| m.insert_temp(egui::Id::unique(REQUEST), req));
        }
        self.sign_in_dom(ctx);
        OPEN_DIALOG.with(|d| d.set(dialog_name(&self.dialog)));
        match self.dialog {
            Dialog::None => {}
            Dialog::SignIn => {}
            Dialog::SignUp => self.sign_up(ctx),
            Dialog::Setup => self.setup(ctx),
            Dialog::Profile => self.profile(ctx),
            Dialog::Password => self.change_password(ctx, None),
            Dialog::People => self.people(ctx),
            Dialog::Settings => self.settings_ui(ctx),
            Dialog::Devices => self.devices_ui(ctx, None),
            Dialog::TwoStep => self.two_step_ui(ctx, None),
            Dialog::Security => self.security_ui(ctx),
        }
        self.restarting_ui(ctx);
        house::show_toast(ctx);
        crate::avatar::editor_ui(ctx);
    }

    fn load_storage(&mut self, ctx: &egui::Context) {
        self.storage = None;
        self.storage_pick = None;
        self.storage_use = false;
        self.storage_picker = None;
        call(&self.inbox, ctx, Method::Get, "api/storage", None, Reply::Storage);
    }

    /// Opens the folder picker over the folders the server can reach (`prefix`: test targets).
    fn open_storage_picker(&mut self, prefix: &str) {
        use crate::folderpick::{FolderPick, Place};
        let Some(v) = &self.storage else { return };
        let location = v["location"].as_str().unwrap_or("the server").to_string();
        let at = self.storage_pick.clone().unwrap_or_default();
        let at = if storage_folders(v, "folders").contains(&at) { at } else { String::new() };
        let mut pick = FolderPick::new("Choose where files are kept", "Use", prefix, vec![Place { id: String::new(), label: location }], "", &at);
        let (folders, here) = storage_children(v, &at);
        pick.set_folders("", &at, folders);
        pick.block_here("", &at, here);
        self.storage_picker = Some(pick);
    }

    /// The open storage picker: browse (from the list the server already sent), cancel, or take
    /// the chosen folder (the confirm button underneath still has to be pressed).
    fn storage_picker_ui(&mut self, ctx: &egui::Context) {
        use crate::folderpick::Ask;
        STORAGE_STATE.with(|s| {
            *s.borrow_mut() =
                json!({ "pick": self.storage_pick, "use": self.storage_use, "picker": self.storage_picker.as_ref().map(|p| p.snapshot()) })
        });
        let (Some(pick), Some(v)) = (self.storage_picker.as_mut(), self.storage.as_ref()) else { return };
        match pick.show(ctx) {
            None => {}
            Some(Ask::Browse { place, at }) => {
                let (folders, here) = storage_children(v, &at);
                pick.set_folders(&place, &at, folders);
                pick.block_here(&place, &at, here);
                ctx.request_repaint();
            }
            Some(Ask::Cancel) => self.storage_picker = None,
            Some(Ask::Use { at, .. }) => {
                self.storage_use = storage_has_files(v, &at);
                self.storage_pick = Some(at);
                self.folders_reveal = true;
                self.storage_picker = None;
            }
        }
    }

    /// Where files are kept (owner): the folder in use, and a list of the folders the server can
    /// reach to choose another. Files move there (or, if StarSheets files are already there,
    /// StarSheets can switch to those); the server then restarts.
    /// A storage choice is waiting for Cancel / Use this folder.
    fn storage_pending(&self) -> bool {
        let Some(v) = &self.storage else { return false };
        self.storage_pick.as_ref().is_some_and(|p| p != v["current"].as_str().unwrap_or(""))
    }

    /// Storage used (owner, in Settings > Folders): where files are kept and choosing another
    /// folder. Returns the rect of its own Cancel / Use bar when one is showing.
    fn storage_body(&mut self, ui: &mut Ui, ctx: &egui::Context) -> Option<egui::Rect> {
        let v = self.storage.clone()?;
        let location = v["location"].as_str().unwrap_or("the server");
        let current = v["current"].as_str().unwrap_or("");
        let here = |p: &str| if p.is_empty() { location.to_string() } else { format!("{location} › {}", p.replace('/', " › ")) };
        let heading = house::section(ui, "Where files are kept");
        house::target(ctx, "settings:storage", heading.rect);
        // Card #145: where this account's My files really is, by the data folder's own name (never a host path).
        let username = me().map(|m| m.username).unwrap_or_default();
        let stored = stored_line(location, &username);
        let line = ui.label(RichText::new(&stored).small().color(theme::text_dim()));
        house::target(ctx, "settings:storage:stored", line.rect);
        STORAGE_STORED.with(|s| *s.borrow_mut() = stored);
        house::gap(ui);
        let pick = self.storage_pick.clone().unwrap_or_else(|| current.to_string());
        let hint = if pick == current {
            "These are the folders the server can reach; to offer others, give the server a bigger folder when it's installed.".to_string()
        } else {
            format!("Chosen: {}", here(&pick))
        };
        let r = house::button_row(ui, "settings:storage:choose", &format!("Now: {}", here(current)), &hint, "Choose folder…", !self.busy);
        if r.clicked() {
            self.open_storage_picker("settings:storage");
        }
        if pick == current {
            return None;
        }
        let top = ui.cursor().top();
        house::gap(ui);
        if storage_has_files(&v, &pick) {
            ui.radio_value(
                &mut self.storage_use,
                true,
                "Use the Starbase files already in that folder (accounts there too: you may need to sign in again)",
            );
            ui.radio_value(&mut self.storage_use, false, "Move my files there");
        } else {
            house::note(
                ui,
                "Your spreadsheets, folders, versions, bin and accounts move there. Nobody can have a spreadsheet open while it happens; Starbase restarts afterwards (a few seconds).",
            );
        }
        let act = house::actions(ui, &["Cancel", "Use this folder"]);
        let bar = egui::Rect::from_min_max(egui::pos2(ui.min_rect().left(), top), egui::pos2(ui.min_rect().right(), ui.cursor().top()));
        if self.folders_reveal {
            // Opened editors scroll to the top of the area (card 116 A3).
            ui.scroll_to_rect(bar, Some(egui::Align::TOP));
            self.folders_reveal = false;
        }
        self.storage_act(ctx, act);
        Some(bar)
    }

    fn storage_act(&mut self, ctx: &egui::Context, act: Option<usize>) {
        match act {
            Some(0) => self.storage_pick = None,
            Some(_) if !self.busy => {
                self.busy = true;
                self.error = None;
                let body = json!({ "folder": self.storage_pick.clone().unwrap_or_default(), "mode": if self.storage_use { "use" } else { "move" } });
                call(&self.inbox, ctx, Method::Post, "api/storage", Some(body), |v| {
                    if v["restarting"].as_bool().unwrap_or(false) { Reply::Restarting } else { Reply::Reload }
                });
            }
            _ => {}
        }
    }

    /// Backups (owner): where they go, once a day at what hour, the recovery key, how the last
    /// one went, "Back up now", and the backups kept, each with "Restore" (copies your files from
    /// then into a new folder; nothing is overwritten). See the server's backup.rs.
    fn load_owner_tab(&mut self, ctx: &egui::Context) {
        if self.settings_tab == 2 {
            self.server_signup_loaded = false;
            self.server_preview_loaded = false;
            call(&self.inbox, ctx, Method::Get, "api/signup/settings", None, signup_reply);
            call(&self.inbox, ctx, Method::Get, "api/link-preview/settings", None, link_preview_reply);
            self.load_storage(ctx);
        }
    }

    /// "Joining and links" (owner, card 116 A3, pending James): the Sign-up and Link previews
    /// switches that had their own Server tab, now at the end of Server folders.
    fn joining_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let mut save_signup = false;
        let mut save_preview = false;
        let before = (self.signup_on, self.signup_secret.clone(), self.link_preview_on);
        {
            let heading = house::section(ui, "Joining and links");
            house::target(ctx, "settings:folders:joining", heading.rect);
            if !self.server_signup_loaded || !self.server_preview_loaded {
                house::note(ui, "Loading server settings…");
                return;
            }
            house::gap(ui);
            let signup = house::switch_row(
                ui,
                "settings:signup",
                "Let people make their own account",
                "Adds a sign-up choice to the sign-in box. Only turn this on if strangers can't reach your server, or set a code.",
                &mut self.signup_on,
                true,
            );
            let mut changed = signup.changed();
            if self.signup_on {
                ui.add_space(house::L);
                let r = Self::field(ui, &mut self.signup_secret, "Sign-up code (optional, you give it out)", false);
                changed |= r.lost_focus();
            }
            if changed {
                save_signup = true;
            }
            house::gap(ui);
            let r = house::switch_row(
                ui,
                "settings:link-preview",
                "Show a page preview when hovering a link",
                "The server fetches that page's title and picture to show on a card. Off by default; web addresses on your own network are never fetched.",
                &mut self.link_preview_on,
                true,
            );
            LINK_PREVIEW_SHOWN.with(|c| c.set(Some(self.link_preview_on)));
            if r.changed() {
                save_preview = true;
            }
        }
        // Both wait for the window's Save (card 130); Cancel puts the switches back.
        let _ = ctx;
        if save_signup {
            self.draft.signup.get_or_insert((before.0, before.1));
        }
        if save_preview {
            self.draft.preview.get_or_insert(before.2);
        }
    }

    /// The Settings window closed: Save sends every waiting choice, anything else puts them back (card 130).
    /// "Reset my settings to the defaults" (card 142 slice 3b): at once, no confirm; Undo for 8 s.
    /// It replaces any colour scheme preview waiting for Save.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the Settings dialog that calls it is browser-only"))]
    fn reset_settings(&mut self, ctx: &egui::Context) {
        // A second click while Undo waits (a double-click) changes nothing: the first record stays.
        match self.reset_wait.reset(now_ms() as u64, starbase_design::scheme::reset_all) {
            Ok(false) => {}
            Ok(true) => {
                let Some(u) = self.reset_wait.waiting() else { return };
                self.draft.scheme = None;
                self.draft.only_here = None;
                self.draft.scheme_send = Default::default();
                theme::set_scheme(starbase_design::scheme::Scheme::System);
                RESET_UNDO_STATE.with(|c| {
                    *c.borrow_mut() = json!({"names": u.before.keys().collect::<Vec<_>>(), "only_here": u.only_here, "here": u.here.word()})
                });
                self.error = None;
                starbase_design::scheme::say_reset(ctx, crate::appearance::RESET_DONE);
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Once a frame before the Settings tabs: runs the reset's Undo when its own Undo was clicked
    /// (even if a screen drawn earlier this frame already took the message down), else ends the
    /// record once its message is gone or the person signed in changed.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the Settings dialog that calls it is browser-only"))]
    fn tick_reset(&mut self, ctx: &egui::Context) {
        let owner = starbase_design::settings_sync::owner();
        let undo = starbase_design::scheme::reset_frame(&mut self.reset_wait, ctx, now_ms() as u64, owner.as_deref());
        if self.reset_wait.waiting().is_none() {
            RESET_UNDO_STATE.with(|c| *c.borrow_mut() = Json::Null);
        }
        let Some(u) = undo else { return };
        match starbase_design::scheme::undo_reset(&u) {
            Ok(s) => {
                theme::set_scheme(s);
                house::snackbar(ctx, "Settings put back.", None);
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn end_draft(&mut self, ctx: &egui::Context, save: bool) {
        // Card 397: the app's own part (Sheets' formats) may be waiting behind this window; it hears
        // Save or Cancel (the X counts as Cancel) through the shared state.
        starbase_design::settings_catalogue::with_state(ctx, |s| if save { s.save() } else { s.cancel() });
        self.end_own_draft(ctx, save);
    }

    /// Ends this part's own draft only (Save sends it, otherwise it is put back); what other parts
    /// have waiting is not touched.
    fn end_own_draft(&mut self, ctx: &egui::Context, save: bool) {
        let d = std::mem::take(&mut self.draft);
        SETTINGS_WAITING.with(|w| w.borrow_mut().clear());
        if !save {
            if let Some(on) = d.only_here {
                starbase_design::scheme::set_only_here(on);
            }
            if let Some(s) = d.scheme {
                theme::set_scheme(s);
            }
            if let Some((on, code)) = d.signup {
                self.signup_on = on;
                self.signup_secret = code;
            }
            if let Some(on) = d.preview {
                self.link_preview_on = on;
                LINK_PREVIEW_SHOWN.with(|c| c.set(Some(on)));
            }
            return;
        }
        // "Only on this computer" on: the choice stays in this browser only (card 142 slice 3b).
        // Only a scheme picked while the switch is off goes to the account; turning it off only
        // follows the account (review r1 S2).
        if let Some(s) = d.scheme_send.to_send() {
            // Saved to the account through the shared settings engine (card 142); this browser
            // already keeps a copy for the next load (and offline).
            if let Err(e) = starbase_design::scheme::save_to_account(s) {
                self.error = Some(format!("Your colour scheme is kept on this computer but not saved to your account yet: {e}"));
            }
        }
        if let Some(on) = d.faces {
            self.busy = true;
            self.error = None;
            call(&self.inbox, ctx, Method::Post, "api/photos/faces", Some(json!({"on": on})), Reply::FaceSettingsChanged);
        }
        for (k, v) in d.tags {
            call(&self.inbox, ctx, Method::Post, "api/photos/tags", Some(json!({ k: v })), Reply::TagSettingsSaved);
        }
        if d.signup.is_some() {
            let body = json!({ "on": self.signup_on, "code": self.signup_secret.trim() });
            let on = self.signup_on;
            call(&self.inbox, ctx, Method::Post, "api/signup/settings", Some(body), move |_| {
                Reply::SettingsSaved(if on { "Sign-up is on.".into() } else { "Sign-up is off.".into() })
            });
        }
        if d.preview.is_some() {
            let on = self.link_preview_on;
            call(&self.inbox, ctx, Method::Post, "api/link-preview/settings", Some(json!({ "on": on })), move |_| {
                Reply::SettingsSaved(if on { "Link previews are on.".into() } else { "Link previews are off.".into() })
            });
        }
    }

    fn settings_tabs(&mut self, ui: &mut Ui) -> bool {
        let labels = settings_labels(me().is_some_and(|m| m.owner));
        if self.settings_tab >= labels.len() {
            self.settings_tab = 0;
        }
        // The mockup's order (card 130): Appearance, Photos, Folders, Backups, then the app's own tabs.
        let app = starbase_design::ui::settings_app_tabs(ui.ctx());
        let app: Vec<&str> = app.iter().map(String::as_str).collect();
        let mut targets = Vec::new();
        let picked = starbase_design::ui::settings_tabs(ui, theme::look(), self.settings_tab, labels, &app, &mut targets);
        for (name, r) in targets {
            house::target(ui.ctx(), &name, r);
        }
        let changed = picked.is_some();
        match picked {
            // An app tab (e.g. "This spreadsheet"): the app's part takes the window over in place.
            Some(i) if i >= labels.len() => {
                starbase_design::ui::request_settings_tab(ui.ctx(), app[i - labels.len()]);
                // Drive's window closes here; its choices keep waiting for Save (self.draft stays) and are
                // there again when the window comes back to a Drive tab.
                self.dialog = Dialog::None;
            }
            Some(i) => {
                self.settings_tab = i;
                self.load_owner_tab(ui.ctx());
            }
            None => {}
        }
        changed
    }

    fn settings_ui(&mut self, ctx: &egui::Context) {
        if me().is_some_and(|m| m.owner) && self.settings_tab == 3 {
            self.backups_ui(ctx);
            // Backups has its own Close / Save; choices from the other tabs still waiting are put back when it closes.
            if !matches!(self.dialog, Dialog::Settings) {
                // Backups' own Save / Close is not the window's Save or Cancel: Sheets' waiting choices stay.
                self.end_own_draft(ctx, false);
                crate::settings::backups_closed(ctx);
            }
            return;
        }
        let mut close = false;
        self.tick_reset(ctx);
        SETTINGS_WAITING.with(|w| *w.borrow_mut() = self.draft.waiting());
        settings_dialog(ctx, &mut close, |ui| {
            if self.settings_tabs(ui) {
                if self.settings_tab == 1 {
                    call(&self.inbox, ctx, Method::Get, "api/photos/faces", None, Reply::FaceSettings);
                    call(&self.inbox, ctx, Method::Get, "api/photos/tags", None, Reply::TagSettings);
                }
                if self.settings_tab == 2 {
                    self.load_paths(ctx);
                }
                return;
            }
            if self.settings_tab == 0 {
                let area = egui::ScrollArea::vertical().id_salt("settings-appearance").max_height(settings_room(ctx)).auto_shrink([false, true]);
                let before = theme::scheme();
                let out = settings_scroll(ui, area, crate::appearance::ui).inner;
                if out.picked.is_some() || out.here_was.is_some() {
                    // Shown at once as a preview; saved on Save, put back on Cancel.
                    self.draft.scheme.get_or_insert(before);
                }
                if let Some(was) = out.here_was {
                    self.draft.only_here.get_or_insert(was);
                    let on = starbase_design::scheme::only_here();
                    if let Some(s) = self.draft.scheme_send.switched(on, starbase_design::settings_sync::raw("scheme").as_ref()) {
                        theme::set_scheme(s);
                    }
                }
                if let Some(s) = out.picked {
                    self.draft.scheme_send.picked(s);
                }
                if out.reset {
                    self.reset_settings(ctx);
                }
                // The reset's own Undo is read in tick_reset (its message has its own name).
                let _ = house::show_snackbar_in(ctx, SETTINGS_RECT.with(|c| c.get()));
            } else if self.settings_tab == 2 {
                self.folders_ui(ui, ctx);
            } else {
                // Scrolls inside the fixed-height dialog when the window is short.
                let area = egui::ScrollArea::vertical().id_salt("settings-photos").max_height(settings_room(ctx)).auto_shrink([false, true]);
                settings_scroll(ui, area, |ui| self.photos_settings_ui(ui, ctx));
            }
            self.messages(ui);
        });
        // Escape first closes an open storage choice on the Folders tab, then the dialog.
        let pending = self.settings_tab == 2 && self.storage_pending();
        if starbase_design::typing::escape_pressed(ctx) && pending && self.storage_picker.is_none() {
            self.storage_pick = None;
        } else if self.storage_picker.is_none() && (close || starbase_design::typing::escape_pressed(ctx)) {
            self.dialog = Dialog::None;
            self.end_draft(ctx, SETTINGS_SAVE.with(|c| c.replace(false)));
            // Photos People reads the face state again when Settings closes (card 182 PR 6).
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique(FACES_SETTINGS_CHANGED), true));
        }
    }

    fn load_paths(&self, ctx: &egui::Context) {
        if me().is_some_and(|m| m.owner) {
            call(&self.inbox, ctx, Method::Get, "api/server-folders", None, |v| Reply::ServerFolders(v, None, false));
            // The people list feeds "Add to <person>" (card 116 step 3).
            call(&self.inbox, ctx, Method::Get, "api/users", None, people_from);
        }
        if me().is_some() {
            call(&self.inbox, ctx, Method::Get, "api/server-folders/notice", None, |v| Reply::ServerFolders(v, None, true));
            self.paths_asked.set(true);
            call(&self.inbox, ctx, Method::Get, "api/library-roots", None, Reply::LibraryRoots);
            call(&self.inbox, ctx, Method::Get, "api/library-paths", None, |value| Reply::Paths(value, None));
        }
    }

    /// Asks which folders are inside `at` in one place (own My Files or an assigned folder).
    fn browse_path(inbox: &Rc<RefCell<Vec<Reply>>>, ctx: &egui::Context, root: &str, at: &str) {
        let (root, at) = (root.to_string(), at.to_string());
        let payload = json!({"my_files": (!root.is_empty()).then_some(&root), "folder": at});
        call(inbox, ctx, Method::Post, "api/library-folders", Some(payload), move |value| {
            Reply::PathFolders(root, at, serde_json::from_value(value).unwrap_or_default())
        });
    }

    fn path_call(&mut self, ctx: &egui::Context, method: Method, url: String, body: Option<Json>, said: &'static str, undo: Option<PathUndo>) {
        self.busy = true;
        self.error = None;
        self.done = None;
        self.undo_next = undo;
        call(&self.inbox, ctx, method, &url, body, move |value| Reply::Paths(value, Some(said.to_string())));
    }

    /// The snackbar's Undo for the last folder change: takes an added folder off again, or gives a
    /// changed one its old path back.
    fn undo_path(&mut self, ctx: &egui::Context) {
        let Some(undo) = self.path_undo.take() else { return };
        let kind = undo.kind;
        let first = match undo.id {
            Some(id) => Some((Method::Post, format!("api/library-paths/{kind}/{id}"), Some(json!({"path": undo.path})))),
            None => {
                let lists = self.paths.clone().unwrap_or_default();
                let found = lists[list_key(kind)].as_array().and_then(|l| l.iter().find(|e| e["path"].as_str() == Some(undo.path.as_str())).cloned());
                found.as_ref().and_then(|e| e["id"].as_str()).map(|id| (Method::Delete, format!("api/library-paths/{kind}/{id}"), None))
            }
        };
        // Card 170: then the folders the change took off come back, in their old places.
        let mut back = undo.removed;
        back.sort_by_key(|e| e["at"].as_u64());
        self.path_queue = back
            .iter()
            .map(|e| {
                (
                    Method::Post,
                    format!("api/library-paths/{kind}"),
                    Some(json!({"path": e["path"], "label": e["label"], "id": e["id"], "at": e["at"]})),
                )
            })
            .collect();
        let said = if self.path_queue.is_empty() { "Change undone." } else { "Change undone. Folders put back." };
        match first.or_else(|| self.path_queue.pop_front()) {
            Some((method, url, body)) => self.path_call(ctx, method, url, body, said, None),
            None => self.path_queue.clear(),
        }
    }

    /// Settings > Folders (card 139): one settings section per list, each a list card of folder
    /// rows (pencil = change folder, ✕ = take off the list after an in-row "Are you sure?"), with
    /// "+ Add folder" under it. Done messages are a bottom-left snackbar with Undo.
    fn folders_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some(paths) = self.paths.clone() else {
            // Never wait forever: if no request went out (sign-in details not there yet when the tab opened), ask now.
            if !self.paths_asked.get() {
                self.load_paths(ctx);
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            house::note(ui, LOADING_FOLDERS);
            return;
        };
        let username = me().map(|m| m.username).unwrap_or_default();
        let lists = [(
            "drive",
            "Drive folders",
            "These folders show in Drive's menu under My files, in this order. Remove only takes a folder off this list; it never deletes it.",
        )];
        let mut state = json!({"editor": null, "confirm": null});
        let owner = me().is_some_and(|m| m.owner);
        let sections: &[&str] = if owner { &["Your folders", "Server folders", "Storage used"] } else { &["Your folders"] };
        // The jump bar (card 118): always shown for the owner (three sections), pinned under the tabs,
        // the current section highlighted, Back to top once scrolled. As wide as the list (not the
        // scroll bar), with its own opaque background so nothing scrolls into view behind it.
        let strip_h = if owner { 44.0 } else { 0.0 };
        let current = (0..sections.len()).rev().find(|&i| self.folder_tops[i] <= self.folders_offset + 4.0).unwrap_or(0);
        let strip_w = (ui.available_width() - ui.spacing().scroll.allocated_width()).max(0.0);
        // Room for the strip; it is drawn after the list (below), so its background covers whatever scrolls under it.
        let strip_rect = ui.allocate_space(egui::vec2(strip_w, strip_h)).1;
        state["strip"] = json!({"shown": owner, "section": sections[current], "back_to_top": owner && self.folders_offset > 1.0});
        let pending = owner && self.storage_pending();
        let bar_h = if pending { 44.0 } else { 0.0 };
        // One scroll area under the fixed title and tabs; it leaves room for the sticky Save bar.
        let room = settings_room(ctx) - strip_h - bar_h;
        let mut area = egui::ScrollArea::vertical()
            .id_salt("settings-folders")
            .max_height(room)
            .auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
        if let Some(y) = self.folders_jump.take() {
            area = area.vertical_scroll_offset(y);
        }
        let mut tops = [0.0f32; 3];
        let mut own_bar = None;
        let out = settings_scroll(ui, area, |ui| {
            let origin = ui.min_rect().top();
            self.shared_notes_ui(ui, ctx);
            tops[0] = ui.cursor().top() - origin;
            // The owner's jump bar already names "Your folders"; a heading under it said it twice.
            if owner {
                let at = ui.cursor().left_top();
                house::target(ctx, "settings:folders:section:0", egui::Rect::from_min_size(at, egui::vec2(ui.available_width(), 1.0)));
            } else {
                let heading = house::section(ui, sections[0]);
                house::target(ctx, "settings:folders:section:0", heading.rect);
                house::gap(ui);
            }
            for (n, (kind, title, help)) in lists.into_iter().enumerate() {
                if n > 0 {
                    house::divider(ui);
                }
                let top = ui.cursor().top();
                house::settings_section(ui, title, help, |ui| {
                    self.path_list_ui(ui, ctx, kind, &paths, &username, &mut state);
                });
                let heading = egui::Rect::from_min_max(egui::pos2(ui.min_rect().left(), top), egui::pos2(ui.min_rect().right(), top + 20.0));
                house::target(ctx, &format!("settings:folders:{kind}"), heading);
            }
            if !owner {
                // Card 118: a person who cannot add server folders is told who can.
                house::gap(ui);
                let r = ui.label(RichText::new("Need a folder that isn't listed? Ask the owner of this server.").weak());
                house::target(ctx, "settings:folders:ask-owner", r.rect);
            }
            if owner {
                house::divider(ui);
                tops[1] = ui.cursor().top() - origin;
                self.server_folders_ui(ui, ctx);
                house::gap(ui);
                self.joining_ui(ui, ctx);
                house::divider(ui);
                tops[2] = ui.cursor().top() - origin;
                let heading = house::section(ui, sections[2]);
                house::target(ctx, "settings:folders:section:2", heading.rect);
                house::gap(ui);
                if self.storage.is_none() {
                    house::note(ui, "Loading…");
                }
                own_bar = self.storage_body(ui, ctx);
            }
            ui.add_space(24.0);
        });
        self.folder_tops = tops;
        house::target(ctx, "settings:folders:list", out.inner_rect);
        if owner {
            // Card 118: the jump bar is always there, pinned under the tabs; opaque down to the list
            // edge so a heading scrolling up never peeks out above the list.
            let fill = ui.visuals().window_fill();
            let cover = egui::Rect::from_min_max(strip_rect.min, egui::pos2(strip_rect.max.x, out.inner_rect.top().max(strip_rect.bottom())));
            ui.painter().rect_filled(cover, 0.0, fill);
            match crate::server_folders::jump_bar(ui, strip_rect, sections, current, self.folders_offset > 1.0) {
                Some(Some(i)) => self.folders_jump = Some(self.folder_tops[i]),
                Some(None) => self.folders_jump = Some(0.0),
                None => {}
            }
        }
        self.folders_offset = out.state.clamped_offset().y;
        // Sticky Save bar: while the storage choice is open and its own bar is out of view.
        let bar_seen = own_bar.is_some_and(|r| out.inner_rect.contains_rect(r));
        let mut sticky = false;
        if pending && !bar_seen {
            sticky = true;
            let r = ui.horizontal(|ui| house::actions(ui, &["Cancel", "Use this folder"]));
            house::target(ctx, "settings:folders:sticky-save", r.response.rect);
            self.storage_act(ctx, r.inner);
        } else if pending {
            ui.add_space(bar_h);
        }
        state["sticky_save"] = json!(sticky);
        state["storage_pending"] = json!(pending);
        state["scroll"] = json!(self.folders_offset);
        if owner {
            self.storage_picker_ui(ctx);
        }
        // The reset's message has its own name, so its Undo never fires here (review r1 S1).
        if house::show_snackbar_in(ctx, SETTINGS_RECT.with(|c| c.get())) {
            if let Some(calls) = self.server_undo.take() {
                self.server_run(ctx, calls, "Folder given back.", None);
            } else {
                self.undo_path(ctx);
            }
        }
        // Card 339: the folders snapshot is built only while a test or kit is attached.
        let snapping = crate::hookgate::on();
        if snapping {
            state["server"] = self.server_folders.as_ref().map_or(Json::Null, |v| v["folders"].clone());
            state["notes"] = json!(self.shared_notes);
            state["server_undo"] = json!(self.server_undo.as_ref().and_then(|c| c.first()).map(|c| &c.path));
            state["server_undo_from"] = json!(self.server_undo.as_ref().map(|c| c.iter().map(|c| &c.who).collect::<Vec<_>>()));
            state["server_rows"] = json!(self.server_folders.as_ref().map_or(0, |v| crate::server_folders::rows(v).len()));
            state["picker"] = self.server_picker.as_ref().map_or(Json::Null, |(path, p)| {
                let order: Vec<&str> = p.order().iter().map(|&i| p.people[i].username.as_str()).collect();
                json!({"path": path, "count": p.count_line(), "search": p.search, "order": order,
                       "chosen": p.chosen.iter().map(|(u, a)| (u.clone(), a.word())).collect::<std::collections::BTreeMap<_, _>>()})
            });
        }
        self.picker_ui(ctx, &username);
        if snapping {
            if let Some(e) = &self.path_editor {
                let mut editor = e.pick.snapshot();
                editor["kind"] = json!(e.kind);
                editor["editing"] = json!(e.id.is_some());
                editor["root"] = editor["place"].clone();
                state["editor"] = editor;
            }
            state["undo"] =
                json!(self.path_undo.as_ref().map(|u| json!({"kind": u.kind, "path": u.path, "change": u.id.is_some(), "removed": u.removed.len()})));
            crate::hookgate::built();
            FOLDERS_STATE.with(|s| *s.borrow_mut() = state);
        }
    }

    /// One Settings list of folders (Drive folders, Photos' "only these" and "Other folders"):
    /// rows with change/remove, "No folders yet", and "+ Add folder" (card 139, card 170).
    fn path_list_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, kind: &'static str, paths: &Json, username: &str, state: &mut Json) {
        let entries: Vec<Json> = paths[list_key(kind)].as_array().cloned().unwrap_or_default();
        let mut shown = Vec::new();
        house::list(ui, &format!("settings:folders:{kind}:list"), |ui| {
            for entry in &entries {
                let id = entry["id"].as_str().unwrap_or_default().to_string();
                let path = entry["path"].as_str().unwrap_or_default().to_string();
                let label = entry["label"].as_str().unwrap_or_default();
                let available = entry["available"].as_bool() != Some(false);
                let row = FolderRow::new(username, &path, label, available);
                shown.push(json!({"path": path, "label": label, "available": entry["available"], "name": row.name, "detail": row.detail}));
                let t = format!("settings:folders:{kind}:row:{path}");
                if self.remove_ask.as_ref().is_some_and(|(k, i)| *k == kind && *i == id) {
                    state["confirm"] = json!({"kind": kind, "path": path, "name": row.name});
                    let question = format!("Take \u{201c}{}\u{201d} off this list?", row.name);
                    let answer = ui
                        .add_enabled_ui(!self.busy, |ui| house::confirm_inline(ui, &t, &question, "Your files stay where they are.", "Remove"))
                        .inner;
                    // The old names stay for scripts: `…:remove-ok`, `…:remove-cancel`.
                    for (from, to) in [("confirm", "remove-ok"), ("cancel", "remove-cancel")] {
                        if let Some(r) = house::target_rect(ctx, &format!("{t}:{from}")) {
                            house::target(ctx, &format!("settings:folders:{kind}:{to}:{path}"), r);
                        }
                    }
                    match answer {
                        Some(true) => self.path_call(ctx, Method::Delete, format!("api/library-paths/{kind}/{id}"), None, "Folder removed.", None),
                        Some(false) => self.remove_ask = None,
                        None => {}
                    }
                    continue;
                }
                let actions = [(house::Action::Edit, "Change folder"), (house::Action::Remove, "Remove from list")];
                let clicked = ui
                    .add_enabled_ui(!self.busy, |ui| {
                        house::list_row(
                            ui,
                            &t,
                            &house::Row { icon: Some("folder"), name: &row.name, detail: &row.detail, problem: !available, actions: &actions },
                        )
                    })
                    .inner;
                // Same names as before card 139, so older scripts keep working.
                for (action, name) in [("edit", "edit"), ("remove", "remove")] {
                    if let Some(r) = house::target_rect(ctx, &format!("{t}:{action}")) {
                        house::target(ctx, &format!("settings:folders:{kind}:{name}:{path}"), r);
                    }
                }
                match clicked {
                    Some(house::Action::Edit) => {
                        let (root, at) = crate::folderlist::split_root(username, &self.mounts, &path);
                        self.open_picker(ctx, kind, Some(id.clone()), &root, &at);
                    }
                    Some(house::Action::Remove) => self.remove_ask = Some((kind, id.clone())),
                    _ => {}
                }
            }
            if entries.is_empty() {
                house::list_empty(ui, "No folders yet");
            }
        });
        ui.add_space(house::S);
        if self.pending.as_ref().is_some_and(|p| p.kind == kind) {
            self.pending_card_ui(ui, ctx, kind);
            if let Some(p) = &self.pending {
                let (tone, text, n) = match &p.answer {
                    Some(PathAnswer::Refused(t)) => ("refused", t.clone(), 0),
                    Some(PathAnswer::Warn(t, n)) => ("warning", t.clone(), *n),
                    Some(PathAnswer::Fine) => ("fine", String::new(), 0),
                    None => ("checking", String::new(), 0),
                };
                state["card"] = json!({"list": kind, "shown": p.shown, "tone": tone, "text": text, "removes": n});
            }
            state[list_key(kind)] = json!(shown);
            return;
        }
        let add = ui.add_enabled(!self.busy && self.path_editor.is_none(), house::add_button("Add folder"));
        house::target(ctx, &format!("settings:folders:{kind}:add"), add.rect);
        if add.clicked() {
            self.remove_ask = None;
            self.open_picker(ctx, kind, None, "", "");
        }
        state[list_key(kind)] = json!(shown);
    }

    /// One-time notes: "The owner shared “Media” with you." with "Got it" (card 116, James answer b).
    fn shared_notes_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if self.shared_notes.is_empty() {
            return;
        }
        let names = self.shared_notes.iter().map(|n| format!("\u{201c}{n}\u{201d}")).collect::<Vec<_>>().join(", ");
        let text = format!("The owner shared {names} with you.");
        let r = house::button_row(ui, "settings:folders:notice:ok", &text, "Choose it with Add folder below, under Drive or Photos.", "Got it", true);
        if r.clicked() {
            self.shared_notes.clear();
            call(&self.inbox, ctx, Method::Delete, "api/server-folders/notice", None, |v| Reply::ServerFolders(v, None, true));
        }
        house::divider(ui);
    }

    /// Sends server-folder changes one at a time (card 118: a picker's Done or Remove can change
    /// several accounts); the snackbar says `said` once the last one is back, with Undo when `undo` is given.
    fn server_run(
        &mut self,
        ctx: &egui::Context,
        calls: Vec<crate::server_folders::Call>,
        said: &str,
        undo: Option<Vec<crate::server_folders::Call>>,
    ) {
        self.server_queue = calls.into();
        self.server_undo_next = undo;
        if let Some(first) = self.server_queue.pop_front() {
            self.send_server(ctx, first, said.to_string());
        }
    }

    fn send_server(&mut self, ctx: &egui::Context, c: crate::server_folders::Call, said: String) {
        self.busy = true;
        self.error = None;
        let method = if c.give { Method::Post } else { Method::Delete };
        call(&self.inbox, ctx, method, "api/server-folders", Some(c.body()), move |v| Reply::ServerFolders(v, Some(said), false));
    }

    /// Everyone the picker and the faces know: (username, name, colour, owner); me when the list isn't in yet.
    fn everyone(&self) -> Vec<(String, String, String, bool)> {
        let mut all: Vec<_> = self.people.iter().map(|p| (p.me.username.clone(), p.me.name.clone(), p.me.colour.clone(), p.me.owner)).collect();
        if let Some(m) = me().filter(|m| !all.iter().any(|a| a.0 == m.username)) {
            all.push((m.username, m.name, m.colour, m.owner));
        }
        all
    }

    /// Server folders (owner, card 118): one row per folder the server was given, the faces of
    /// who has it and Share… (the people picker), or Remove for a missing one (off everyone, Undo).
    fn server_folders_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        use crate::server_folders as sf;
        let help = "Folders the server was given to share (set up in the server's setup file). Share\u{2026} picks who sees each one. Taking someone off never deletes the folder.";
        let rows = self.server_folders.as_ref().map(sf::rows).unwrap_or_default();
        let all = self.everyone();
        let who = |u: &str| {
            all.iter()
                .find(|a| a.0 == u)
                .map_or((u.to_string(), String::new()), |a| (if a.1.is_empty() { a.0.clone() } else { a.1.clone() }, a.2.clone()))
        };
        let act = house::settings_section(ui, "Server folders", help, |ui| sf::list_ui(ui, &rows, &who, !self.busy));
        match act {
            Some(sf::RowAct::Share(path)) => {
                if let Some(row) = rows.iter().find(|r| r.path == path) {
                    let me = me().map(|m| m.username).unwrap_or_default();
                    let has = row.people.iter().cloned().collect();
                    let picker = starbase_design::ui::people_picker::PeoplePicker::new(
                        &format!("Share \u{201c}{}\u{201d}", row.name),
                        "People you tick see this server folder under Drive folders.",
                        sf::pick_people(&all, &me),
                        has,
                    );
                    self.server_picker = Some((path, picker));
                }
            }
            Some(sf::RowAct::RemoveAll(path)) => {
                if let Some(row) = rows.iter().find(|r| r.path == path) {
                    let (off, back) = sf::remove_all(row);
                    let said = if off.len() > 1 { "Folder removed from everyone." } else { "Folder removed." };
                    self.server_run(ctx, off, said, Some(back));
                }
            }
            None => {}
        }
        self.server_picker_ui(ctx);
    }

    /// The open Share… dialog; Done sends what changed.
    fn server_picker_ui(&mut self, ctx: &egui::Context) {
        use starbase_design::ui::people_picker::Answer;
        let Some((path, picker)) = self.server_picker.as_mut() else { return };
        let out = picker.show(ctx, &house::look_in(house::BLUE), "settings:folders:share");
        if let Some(r) = out.dialog {
            house::target(ctx, "settings:folders:share:dialog", r);
        }
        if let Some(r) = out.search {
            house::target(ctx, "settings:folders:share:search", r);
        }
        for (u, tick, menu) in &out.rows {
            house::target(ctx, &format!("settings:folders:share:tick:{u}"), *tick);
            house::target(ctx, &format!("settings:folders:share:access:{u}"), *menu);
        }
        for (u, word, r) in &out.options {
            house::target(ctx, &format!("settings:folders:share:option:{u}:{word}"), *r);
        }
        for (r, name) in out.buttons.iter().zip(["cancel", "done"]) {
            house::target(ctx, &format!("settings:folders:share:{name}"), *r);
        }
        match out.answer {
            Answer::Open => {}
            Answer::Cancel => self.server_picker = None,
            Answer::Done => {
                let calls = crate::server_folders::share_calls(path, &picker.changes());
                self.server_picker = None;
                if !calls.is_empty() {
                    self.server_run(ctx, calls, "Sharing saved.", None);
                }
            }
        }
    }

    /// The picker's places: the folders the owner assigned (Media, Study, ...) first (card #145),
    /// My files after them.
    fn mount_places(&self) -> Vec<crate::folderpick::Place> {
        use crate::folderpick::Place;
        let mut places: Vec<Place> = self.mounts.iter().map(|(id, path)| Place { id: id.clone(), label: path.clone() }).collect();
        places.push(Place { id: String::new(), label: crate::folderlist::MY_SPACE.into() });
        places
    }

    /// Opens the folder picker (card #71) for list `kind`, looking at `at` in place `root`.
    fn open_picker(&mut self, ctx: &egui::Context, kind: &'static str, id: Option<String>, root: &str, at: &str) {
        use crate::folderpick::{Ask, FolderPick};
        let mut places = self.mount_places();
        if kind == "photos-only" {
            places.retain(|p| p.id.is_empty());
        }
        let list = if kind == "drive" { "Drive" } else { "Photos" };
        let (title, verb) =
            if id.is_some() { (format!("Change the folder for {list}"), "Use") } else { (format!("Choose a folder for {list} to show"), "Choose") };
        let pick = FolderPick::new(&title, verb, &format!("settings:folders:{kind}"), places, root, at);
        if let Ask::Browse { place, at } = pick.browse() {
            Self::browse_path(&self.inbox, ctx, &place, &at);
        }
        self.pending = None;
        self.path_editor = Some(PathEditor { kind, id, pick });
    }

    /// The open folder picker: browse, cancel, or save the chosen folder to the list.
    fn picker_ui(&mut self, ctx: &egui::Context, username: &str) {
        use crate::folderpick::Ask;
        let Some(editor) = self.path_editor.as_mut() else { return };
        match editor.pick.show(ctx) {
            None => {}
            Some(Ask::Browse { place, at }) => Self::browse_path(&self.inbox, ctx, &place, &at),
            Some(Ask::Cancel) => self.path_editor = None,
            Some(Ask::Use { place, at }) => {
                // Card 170 (frames S1, S2): the picker only chooses; back in Settings an inline
                // card shows the folder, the server's answer, and Cancel / Save.
                let (kind, id) = (editor.kind, editor.id.clone());
                let place_label = editor.pick.crumbs().first().cloned().unwrap_or_default();
                let Some(path) = crate::folderlist::join_root(username, &self.mounts, &place, &at) else { return };
                let shown = std::iter::once(place_label)
                    .chain(at.split('/').filter(|p| !p.is_empty()).map(str::to_string))
                    .collect::<Vec<_>>()
                    .join(" \u{203a} ");
                self.path_editor = None;
                self.check_seq += 1;
                self.pending = Some(PendingAdd { kind, id, path, shown, seq: self.check_seq, answer: None });
                self.send_check(ctx);
            }
        }
    }

    /// Card 170: asks the server whether the pending folder can be saved (dry run, the same rules
    /// as Save), so the card shows a refusal or a removal warning before Save.
    fn send_check(&self, ctx: &egui::Context) {
        let Some(p) = &self.pending else { return };
        let url = match &p.id {
            Some(id) => format!("api/library-paths/{}/{id}", p.kind),
            None => format!("api/library-paths/{}", p.kind),
        };
        let (inbox, ctx, seq) = (self.inbox.clone(), ctx.clone(), p.seq);
        let body = serde_json::to_vec(&json!({"path": p.path, "check": true})).unwrap_or_default();
        wasm_bindgen_futures::spawn_local(async move {
            let reply = match fetch(Method::Post, &url, Some(body), None).await {
                Ok((s, _, bytes)) => Reply::PathChecked(seq, s, serde_json::from_slice(&bytes).unwrap_or_default()),
                Err(e) => Reply::PathChecked(seq, 0, json!({"error": e})),
            };
            inbox.borrow_mut().push(reply);
            ctx.request_repaint();
        });
    }

    /// The inline "Add folder" card under list `kind` (frames S1, S2): the chosen folder, the
    /// server's answer, Cancel and Save ("Save and remove N" when smaller folders come off).
    fn pending_card_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, kind: &'static str) {
        let Some(p) = self.pending.as_ref().filter(|p| p.kind == kind) else { return };
        let t = format!("settings:folders:{kind}:card");
        let (title, shown) = (if p.id.is_some() { "Change folder" } else { "Add folder" }, p.shown.clone());
        let answer = p.answer.clone();
        let mut act = None;
        let r = house::card_outlined_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(RichText::new(title).small().weak());
            let path = ui.label(RichText::new(&shown).strong());
            house::target(ctx, &format!("{t}:path"), path.rect);
            let tone = match &answer {
                Some(PathAnswer::Refused(why)) => Some((starbase_design::ui::MessageTone::Problem, why.clone())),
                Some(PathAnswer::Warn(text, _)) => Some((starbase_design::ui::MessageTone::Warning, text.clone())),
                _ => None,
            };
            if let Some((tone, text)) = tone {
                ui.add_space(4.0);
                if let Some(r) = starbase_design::ui::inline_message(ui, crate::theme::look(), tone, &text) {
                    house::target(ctx, &format!("{t}:message"), r.rect);
                }
            }
            let save = match &answer {
                Some(PathAnswer::Warn(_, n)) => Some(format!("Save and remove {n}")),
                Some(PathAnswer::Fine) => Some("Save".to_string()),
                _ => None,
            };
            ui.add_space(4.0);
            let label = save.clone().unwrap_or_else(|| "Save".into());
            let look = crate::theme::look();
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 32.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = house::S;
                let s = ui.add_enabled(save.is_some() && !self.busy, starbase_design::ui::primary_button(look, &label));
                let c = ui.add(starbase_design::ui::secondary_button(look, "Cancel"));
                house::target(ctx, &format!("{t}:save"), s.rect);
                house::target(ctx, &format!("{t}:cancel"), c.rect);
                house::target(ctx, &label, s.rect);
                house::target(ctx, "Cancel", c.rect);
                act = if c.clicked() {
                    Some(0)
                } else if s.clicked() {
                    Some(1)
                } else {
                    None
                };
            });
        });
        house::target(ctx, &t, r.response.rect);
        if matches!(answer, Some(PathAnswer::Refused(_))) {
            // The mockup's tip under a refusal (frame S1).
            house::note(
                ui,
                "Other refusals use the same sentence: \u{201c}\u{2026}inside My files.\u{201d} for any folder in your own space, and \u{201c}\u{2026}inside Everyone's files.\u{201d} (owner) for another person's space.",
            );
        }
        match act {
            Some(0) => self.pending = None,
            Some(1) => self.save_pending(ctx),
            _ => {}
        }
    }

    /// Save on the inline card: adds (or changes) the folder, taking smaller ones off when warned.
    fn save_pending(&mut self, ctx: &egui::Context) {
        let Some(p) = self.pending.clone() else { return };
        let remove_inside = matches!(p.answer, Some(PathAnswer::Warn(..)));
        let kind = p.kind;
        match p.id {
            Some(id) => {
                let old = self
                    .paths
                    .as_ref()
                    .and_then(|v| v[list_key(kind)].as_array())
                    .and_then(|l| l.iter().find(|e| e["id"].as_str() == Some(id.as_str())))
                    .and_then(|e| e["path"].as_str())
                    .map(str::to_string);
                let undo = old.filter(|o| *o != p.path).map(|old| PathUndo { kind, id: Some(id.clone()), path: old, removed: Vec::new() });
                let body = json!({"path": p.path, "remove_inside": remove_inside});
                self.path_call(ctx, Method::Post, format!("api/library-paths/{kind}/{id}"), Some(body), "Folder changed.", undo)
            }
            None => {
                let undo = Some(PathUndo { kind, id: None, path: p.path.clone(), removed: Vec::new() });
                let body = json!({"path": p.path, "remove_inside": remove_inside});
                self.path_call(ctx, Method::Post, format!("api/library-paths/{kind}"), Some(body), "Folder added.", undo)
            }
        }
    }

    /// Settings > Photos, card 170 (frame S3): "Look for pictures in" all of My files or only the
    /// listed folders inside it, then "Other folders" outside My files that Photos also shows.
    fn photos_look_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some(paths) = self.paths.clone() else {
            if !self.paths_asked.get() {
                self.load_paths(ctx);
            }
            house::note(ui, LOADING_FOLDERS);
            return;
        };
        let username = me().map(|m| m.username).unwrap_or_default();
        let mut state = json!({});
        let only = paths["photos_mode"].as_str() == Some("only");
        let r = house::section(ui, "Look for pictures in");
        house::target(ctx, "settings:photos:look", r.rect);
        let mut mode = usize::from(only);
        let choices = [
            ("all", "All of My files", "Every picture in My files and its folders."),
            ("only", "Only these folders inside it", "Only the folders listed here."),
        ];
        // Mockup frame S3: the two choices sit close together, no gap between the rows.
        let spacing = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.0;
        for (n, (name, label, hint)) in choices.into_iter().enumerate() {
            let r =
                ui.add_enabled_ui(!self.busy, |ui| house::radio_row(ui, &format!("settings:photos:look:{name}"), &mut mode, n, label, hint)).inner;
            house::target(ctx, &format!("settings:photos:look:{name}"), r.rect);
            if r.changed() {
                let said = if n == 0 { "Photos looks in all of My files." } else { "Photos looks only in the folders listed." };
                self.path_call(ctx, Method::Post, "api/library-paths/photos-mode".into(), Some(json!({"mode": name})), said, None);
            }
        }
        ui.spacing_mut().item_spacing.y = spacing;
        if only {
            ui.horizontal(|ui| {
                ui.add_space(40.0); // under the words, past the radio column
                ui.vertical(|ui| self.path_list_ui(ui, ctx, "photos-only", &paths, &username, &mut state));
            });
        }
        house::divider(ui);
        house::settings_section(ui, "Other folders", "Folders outside My files that Photos also shows in its menu, in this order.", |ui| {
            self.path_list_ui(ui, ctx, "photos", &paths, &username, &mut state);
        });
        state["mode"] = json!(if only { "only" } else { "all" });
        state["undo"] = json!(self.path_undo.as_ref().map(|u| json!({"kind": u.kind, "path": u.path, "removed": u.removed.len()})));
        self.picker_ui(ctx, &username);
        if let Some(e) = &self.path_editor {
            let mut editor = e.pick.snapshot();
            editor["kind"] = json!(e.kind);
            state["editor"] = editor;
        }
        // The reset's message has its own name, so its Undo never fires here (review r1 S1).
        if house::show_snackbar_in(ctx, SETTINGS_RECT.with(|c| c.get())) {
            self.undo_path(ctx);
        }
        PHOTOS_LOOK_STATE.with(|s| *s.borrow_mut() = state);
        house::section_gap(ui);
    }

    fn photos_settings_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        self.photos_look_ui(ui, ctx);
        let mut enabled = photos_available();
        house::caps(ui, "Photos in Drive");
        house::gap(ui);
        let r = house::switch_row(
            ui,
            "settings:photos-enabled",
            "Show Photos in Drive on this browser",
            "Saved in this browser only.",
            &mut enabled,
            true,
        );
        if r.changed()
            && let Some(storage) = browser_settings()
        {
            let _ = storage.set_item(PHOTOS_AVAILABLE, if enabled { "1" } else { "0" });
        }
        house::gap(ui);
        self.scan_now_ui(ui, ctx);
        house::section_gap(ui);
        house::caps(ui, "AI");
        house::note(ui, "Both run on this server and are off until you turn them on.");
        house::gap(ui);
        self.faces_settings_ui(ui, ctx);
        house::gap(ui);
        self.forget_row(ui, ctx, "faces");
        house::gap(ui);
        self.tags_settings_ui(ui, ctx);
        house::gap(ui);
        self.forget_row(ui, ctx, "tags");
        self.forget_dialog(ctx);
        PHOTOS_FORGET_STATE.with(|s| {
            *s.borrow_mut() = json!({
                "ask": self.forget_ask.map(|(kind, everyone)| json!({"kind": kind, "everyone": everyone})),
                "said": self.forget_said,
            })
        });
    }

    /// "Delete all face data…" / "Delete all AI tags…" (card 147): a row with a red-outlined
    /// button that opens the confirm.
    fn forget_row(&mut self, ui: &mut Ui, ctx: &egui::Context, kind: &'static str) {
        let (label, hint, button, name) = if kind == "faces" {
            ("Face data", "Faces found and the names you gave people. Your photos stay.", "Delete all face data…", "settings:photos:delete-faces")
        } else {
            ("Suggested tags", "Tags suggested by AI. Tags you typed yourself stay.", "Delete all AI tags…", "settings:photos:delete-tags")
        };
        let busy = self.busy;
        let clicked = house::setting_row(ui, label, hint, |ui| {
            let r = ui.add_enabled(!busy, house::secondary_in(button, house::ERROR));
            house::target(ctx, name, r.rect);
            r.clicked()
        });
        if clicked {
            self.forget_ask = Some((kind, false));
            self.forget_said = None;
        }
    }

    fn forget_dialog(&mut self, ctx: &egui::Context) {
        let Some((kind, mut everyone)) = self.forget_ask else { return };
        let owner = me().is_some_and(|m| m.owner);
        let whose = if everyone { "everyone's photos on this server" } else { "your photos" };
        let (title, line, action, name) = if kind == "faces" {
            (
                "Delete all face data?",
                format!(
                    "Every face found in {whose}, the names you gave people, merges and 'not this person' choices are deleted. Your photos are never touched. Face recognition is turned off for {whose} so it doesn't rebuild straight away (turn it on again to start over)."
                ),
                "Delete face data",
                "settings:photos:delete-faces-confirm",
            )
        } else {
            (
                "Delete all AI tags?",
                format!(
                    "Every suggested tag on {whose} is deleted. Tags you typed yourself stay, and your photos are never touched. AI tags are turned off for {whose} so they don't come straight back (turn them on again to start over)."
                ),
                "Delete AI tags",
                "settings:photos:delete-tags-confirm",
            )
        };
        let answer = house::confirm_with(ctx, name, title, &line, action, |ui| {
            if owner {
                ui.add_space(house::M);
                let r = house::checkbox(ui, &mut everyone, "For everyone on this server");
                house::target(ctx, &format!("{name}:everyone"), r.rect);
            }
        });
        match answer {
            starbase_design::ui::Confirm::Open => self.forget_ask = Some((kind, everyone)),
            starbase_design::ui::Confirm::Cancel => self.forget_ask = None,
            starbase_design::ui::Confirm::Yes => {
                self.forget_ask = None;
                self.busy = true;
                self.error = None;
                let url = if kind == "faces" { "api/photos/faces/delete" } else { "api/photos/tags/delete" };
                call(&self.inbox, ctx, Method::Post, url, Some(json!({"everyone": everyone})), move |_| Reply::Forgot(kind));
            }
        }
    }

    /// "Scan for new photos now" (card 127, was "Scan now" in the Photos toolbar): calls the
    /// server's scan route itself (`photos_scan`, ticked in `logic`), so it works whether or not
    /// Photos is open, and shows the words the scan leaves in egui memory.
    fn scan_now_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let said: Option<(String, bool, Option<f32>)> = ctx.data(|d| d.get_temp(egui::Id::unique(PHOTOS_SCAN_SAID)));
        let running = said.as_ref().is_some_and(|s| s.1);
        ui.horizontal(|ui| {
            let b = ui.add_enabled(!running, house::secondary_in("Scan for new photos now", house::BLUE));
            house::target(ctx, "settings:photos-scan-now", b.rect);
            if b.clicked() {
                self.photos_scan.start(ctx, &crate::store::Backend::default());
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique(PHOTOS_SCAN_SAID), ("Looking for new photos…".to_string(), true, None::<f32>)));
            }
            if let Some((words, _, _)) = said.filter(|s| !s.0.is_empty()) {
                let l = ui.label(RichText::new(words).size(house::NOTE).color(theme::text_dim()));
                house::target(ctx, "photos:scan-status", l.rect);
            }
        });
        if running {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// AI tags (card 31): the switch, model table, download and progress, from `aitags`.
    fn tags_settings_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let face_busy = self.face_settings.as_ref().is_some_and(|s| s["download"]["busy"].as_bool() == Some(true));
        // Shown with the choices waiting for Save laid over the server's state (card 130).
        let shown = self.tag_settings.as_ref().map(|s| overlay_tags(s, &self.draft.tags));
        let ask = crate::aitags::ui(ui, ctx, shown.as_ref(), self.busy, face_busy);
        let downloading = self.tag_settings.as_ref().is_some_and(|s| s["download"]["busy"].as_bool() == Some(true));
        match ask {
            Some(crate::aitags::Ask::On(on)) => {
                self.draft.tags.insert("on".into(), json!(on));
            }
            Some(crate::aitags::Ask::Model(key)) => {
                self.draft.tags.insert("model".into(), json!(key));
            }
            Some(crate::aitags::Ask::Describe(on)) => {
                self.draft.tags.insert("describe".into(), json!(on));
            }
            Some(crate::aitags::Ask::Download) => {
                self.busy = true;
                self.error = None;
                call(&self.inbox, ctx, Method::Post, "api/photos/tags/models", Some(json!({})), Reply::TagSettingsSaved);
            }
            None => {}
        }
        let tagging = self
            .tag_settings
            .as_ref()
            .is_some_and(|s| s["on"].as_bool() == Some(true) && s["progress"]["done"].as_u64() < s["progress"]["all"].as_u64());
        if downloading || tagging {
            let every = if downloading { 1.0 } else { 5.0 };
            if ctx.input(|i| i.time) - self.tags_polled > every {
                self.tags_polled = ctx.input(|i| i.time);
                call(&self.inbox, ctx, Method::Get, "api/photos/tags", None, Reply::TagSettings);
            }
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(every));
        }
    }

    fn faces_settings_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some(state) = &self.face_settings else {
            house::note(ui, "Loading face recognition settings…");
            return;
        };
        let server_on = state["on"].as_bool().unwrap_or(false);
        let mut on = self.draft.faces.unwrap_or(server_on);
        let busy = state["download"]["busy"].as_bool() == Some(true);
        let note = state["note"].as_str().filter(|n| *n != "Off.").unwrap_or("Turning off face recognition keeps names and groups.").to_string();
        let can = state["can_toggle"].as_bool() == Some(true) && !self.busy && !busy;
        let r = house::switch_row(ui, "settings:faces", "Face recognition", &note, &mut on, can);
        if std::mem::take(&mut self.scroll_faces) {
            r.scroll_to_me(Some(egui::Align::Min));
        }
        if r.changed() {
            // Waits for Save (card 130).
            self.draft.faces = (on != server_on).then_some(on);
        }
        let can_download = state["can_download"].as_bool() == Some(true);
        if can_download {
            house::gap(ui);
        }
        if can_download
            && house::button_row(
                ui,
                "settings:faces-download",
                "Face models",
                "Needed once before face recognition can run.",
                "Download face models",
                !self.busy && !busy,
            )
            .clicked()
        {
            self.busy = true;
            call(&self.inbox, ctx, Method::Post, "api/photos/faces/models", Some(json!({})), |_| Reply::FaceModels);
        }
        if busy {
            house::note(ui, "Downloading face models…");
            if ctx.input(|i| i.time) - self.backup_polled > 2.0 {
                self.backup_polled = ctx.input(|i| i.time);
                call(&self.inbox, ctx, Method::Get, "api/photos/faces", None, Reply::FaceSettings);
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(2));
        }
    }

    fn backups_ui(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let mut cancel = false;
        let mut save = false;
        let mut now = false;
        let mut restore = None;
        let (mut ask_delete, mut delete, mut cancel_delete, mut fresh_now): (Option<String>, Option<String>, bool, bool) = (None, None, false, false);
        let mut master = None;
        let mut show_key = false;
        let mut folder_switch: Option<(String, bool)> = None;
        let Some(v) = self.backup.clone() else {
            settings_dialog(ctx, &mut close, |ui| {
                if self.settings_tabs(ui) {
                    return;
                }
                ui.label(RichText::new("Loading…").color(theme::text_dim()));
                self.messages(ui);
            });
            if close || starbase_design::typing::escape_pressed(ctx) {
                self.dialog = Dialog::None;
            }
            return;
        };
        let set_up = v["set_up"].as_bool().unwrap_or(false);
        let running = v["running"].as_bool().unwrap_or(false);
        // While one runs, look again every two seconds.
        let t = ctx.input(|i| i.time);
        if running {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
            if t - self.backup_polled > 2.0 {
                self.backup_polled = t;
                call(&self.inbox, ctx, Method::Get, "api/backup", None, Reply::Backup);
            }
        }
        let (list, key) = (self.backup_list.clone(), self.backup_key.clone());
        // "Whose files" (sign-in on): your own, each other person the backups hold, everyone's.
        let mine = me().map(|m| m.username).unwrap_or_default();
        let mut whose: Vec<(String, Option<String>)> = vec![("Your own files".into(), None)];
        if self.auth && !self.backup_people.is_empty() {
            for p in &self.backup_people {
                let name = p["name"].as_str().unwrap_or("");
                if name != mine && !name.is_empty() {
                    let label = if p["account"].as_bool().unwrap_or(false) { name.to_string() } else { format!("{name} (no account now)") };
                    whose.push((label, Some(name.to_string())));
                }
            }
            whose.push(("Everyone's files".into(), Some(String::new())));
        }
        if self.backup_whose >= whose.len() {
            self.backup_whose = 0;
        }
        let when = |iso: &str| format!("{} UTC", iso.replace('T', " ").chars().take(16).collect::<String>());
        settings_dialog(ctx, &mut close, |ui| {
            if self.settings_tabs(ui) {
                return;
            }
            let enabled = v["enabled"].as_bool().unwrap_or(true);
            // One scroll area for the whole tab (card 205); the buttons stay below it.
            let area = egui::ScrollArea::vertical().id_salt("settings-backups").max_height(settings_room(ctx) - 56.0).auto_shrink([false, true]);
            settings_scroll(ui, area, |ui| {
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!self.busy, |ui| {
                        let (track, response) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
                        let fill = if enabled { house::house_look().accent } else { theme::text_dim() };
                        ui.painter().rect_filled(track, 12.0, fill);
                        let x = if enabled { track.right() - 12.0 } else { track.left() + 12.0 };
                        ui.painter().circle_filled(egui::pos2(x, track.center().y), 8.0, Color32::WHITE);
                        if response.has_focus() || response.hovered() {
                            ui.painter().rect_stroke(track.expand(2.0), 14.0, egui::Stroke::new(1.0, fill), egui::StrokeKind::Outside);
                        }
                        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), enabled, "Enable backups"));
                        house::target(ctx, "settings:backups-enabled", track);
                        if response.clicked() {
                            master = Some(!enabled);
                        }
                    });
                    house::text(ui, if enabled { "Backups on" } else { "Backups off" });
                });
                if !enabled {
                    house::note(ui, "Scheduled and manual backups are off.");
                }
                house::note(
                    ui,
                    "Starbase can back up files, versions, the bin and accounts daily to a folder you choose: best a disk or NAS share that isn't the one your files are on. Backups are locked with a recovery key.",
                );
                house::gap(ui);
                if set_up {
                    let last = &v["last"];
                    if running {
                        house::text(ui, "Backing up now…");
                    } else if let Some(w) = last["when"].as_str() {
                        let ok = last["ok"].as_bool().unwrap_or(false);
                        let msg = last["message"].as_str().unwrap_or("");
                        let line =
                            if ok { format!("Last backup: {} · {msg}", when(w)) } else { format!("The last backup failed ({}): {msg}", when(w)) };
                        ui.label(RichText::new(line).size(house::BODY).color(if ok { house::GREEN } else { house::ERROR }));
                    } else {
                        house::text(ui, "No backup made yet.");
                    }
                    house::gap(ui);
                }
                house::section(ui, "Backup folder");
                house::note(
                    ui,
                    "The whole path, as the server sees it (with Docker: a disk or share mounted into the container, such as /backups). Empty the first time.",
                );
                ui.add_space(house::S);
                Self::field(ui, &mut self.backup_to, "/backups", false);
                ui.add_space(house::S);
                house::gap(ui);
                house::switch_row(ui, "settings:backup-daily", "Back up every day", "Runs once a day at the time below.", &mut self.backup_on, true);
                house::gap(ui);
                let hours: Vec<String> = (0..24).map(|h| format!("{h:02}:00")).collect();
                let labels: Vec<&str> = hours.iter().map(String::as_str).collect();
                let zone = format!("Server time ({}).", v["timezone"].as_str().unwrap_or("UTC"));
                let hour = &mut self.backup_hour;
                house::setting_row(ui, "Time of day", &zone, |ui| house::select(ui, "backup_hour", 96.0, hour, &labels, &[]));
                if !set_up || self.backup_has_old {
                    house::gap(ui);
                    house::switch_row(
                        ui,
                        "settings:backup-old",
                        "That folder has backups from before",
                        "Use my recovery key to open them.",
                        &mut self.backup_has_old,
                        true,
                    );
                    if self.backup_has_old {
                        ui.add_space(house::S);
                        Self::field(ui, &mut self.backup_old_key, "Recovery key (xxxx-xxxx-…)", false);
                    }
                }
                if let Some(folders) = v["folders"].as_array().filter(|f| !f.is_empty()) {
                    BACKUP_FOLDERS_STATE.with(|s| *s.borrow_mut() = json!(folders));
                    BACKUP_NOTE_STATE.with(|s| *s.borrow_mut() = json!({ "done": self.done, "error": self.error }));
                    house::gap(ui);
                    house::section(ui, "Extra folders");
                    house::note(
                        ui,
                        "Folders the server's administrator connected to an account. Big folders on a NAS are usually better left to the NAS's own snapshots.",
                    );
                    ui.add_space(house::S);
                    for (i, f) in folders.iter().enumerate() {
                        let path = f["path"].as_str().unwrap_or("");
                        let mut on = f["included"].as_bool().unwrap_or(true);
                        let hint = match (on, f["network"].as_bool().unwrap_or(false)) {
                            (true, _) => "Included in Starbase's backup",
                            (false, true) => "Not included: on a network share, which keeps its own snapshots",
                            (false, false) => "Not included in Starbase's backup",
                        };
                        let label = format!("{} › {}", f["account"].as_str().unwrap_or(""), f["name"].as_str().unwrap_or(""));
                        if house::switch_row(ui, &format!("backups:folder:{path}"), &label, hint, &mut on, !self.busy).changed() {
                            folder_switch = Some((path.to_string(), on));
                            if let Some(b) = &mut self.backup {
                                b["folders"][i]["included"] = json!(on);
                            }
                        }
                    }
                } else {
                    BACKUP_FOLDERS_STATE.with(|s| *s.borrow_mut() = json!([]));
                }
                if set_up {
                    house::gap(ui);
                    house::section(ui, "Recovery key");
                    house::note(
                        ui,
                        "Backups can't be opened without it, and it is kept on this server: if the server is lost, so is the key. Keep a copy somewhere else (a password manager, or printed).",
                    );
                    ui.add_space(house::S);
                    match &key {
                        Some(k) => {
                            ui.horizontal(|ui| {
                            ui.label(RichText::new(k).monospace().size(house::BODY).color(theme::text()));
                            if ui.add(house::link("Copy")).clicked() {
                                ui.ctx().copy_text(k.clone());
                                self.done = Some("Recovery key copied.".into());
                            }
                            if ui.add(house::link("Download")).clicked() {
                                let text = format!(
                                    "Starbase backup recovery key\n\n{k}\n\nBackup folder: {}\nThe backups are a restic repository: restic or rustic can open them with this key as the password.\n",
                                    self.backup_to
                                );
                                if let Err(e) = crate::web::download_file("Starbase backup recovery key.txt", text.as_bytes()) {
                                    self.error = Some(e);
                                }
                            }
                        });
                        }
                        None => {
                            if ui.add(house::link("Show recovery key")).clicked() {
                                show_key = true;
                            }
                        }
                    }
                    house::gap(ui);
                    house::section(ui, "Backups kept");
                    house::note(
                        ui,
                        "The last 7 days, 4 weeks and 12 months. Restore copies files from then into a new folder; nothing is overwritten.",
                    );
                    ui.add_space(house::S);
                    if whose.len() > 1 {
                        ui.horizontal(|ui| {
                            house::text(ui, "Whose files");
                            let labels: Vec<&str> = whose.iter().map(|(l, _)| l.as_str()).collect();
                            house::select(ui, "backup_whose", 260.0, &mut self.backup_whose, &labels, &[0, labels.len() - 2]);
                        });
                        house::note(
                            ui,
                            "Someone else's come back beside their own folder; if they have no account here, into yours, named after them.",
                        );
                    }
                    let shown = backup_list_shown(enabled, list.as_deref());
                    let hurt = list.as_ref().map_or(0, |l| l.iter().filter(|b| b["damaged"].is_object()).count());
                    let asked = self.backup_delete_ask.as_deref().map(|i| i.chars().take(8).collect::<String>());
                    BACKUP_LIST_STATE.with(|s| {
                        *s.borrow_mut() = json!({
                            "shown": shown, "count": list.as_ref().map_or(0, Vec::len), "damaged": hurt, "deleteAsk": asked,
                            "frees": self.backup_frees.as_ref().map(|f| f.1.clone()), "folderDamaged": self.backup_folder_damaged,
                            "freshAsk": self.backup_fresh_ask,
                        })
                    });
                    if shown == "off-list" {
                        house::note(ui, BACKUPS_OFF_RESTORE);
                    }
                    match &list {
                        _ if shown == "off" => house::note(ui, BACKUPS_OFF),
                        None => house::note(ui, "Loading…"),
                        Some(l) if l.is_empty() => {
                            house::note(ui, &format!("There are no backups in {} yet.", v["to"].as_str().unwrap_or("that folder")))
                        }
                        Some(l) => {
                            if let Some(line) = backups_damaged_line(hurt) {
                                let r = ui.scope(|ui| house::note(ui, &line)).response.rect;
                                house::target(ctx, "settings:backups:damaged-line", r);
                            }
                            for b in l {
                                let id = b["id"].as_str().unwrap_or("").to_string();
                                let short = b["short"].as_str().unwrap_or("").to_string();
                                let when = format!("{} UTC", b["label"].as_str().unwrap_or("").replace('.', ":"));
                                let damaged = b["damaged"].is_object();
                                let unreadable = b["damaged"]["unreadable"] == true;
                                ui.horizontal(|ui| {
                                    house::text(ui, &when);
                                    house::note(ui, &format!("{} files · {}", b["files"].as_u64().unwrap_or(0), b["size"].as_str().unwrap_or("")));
                                    if damaged {
                                        let mark = if unreadable { "can't be restored" } else { "can't be fully restored" };
                                        let r = ui.scope(|ui| house::note(ui, mark)).response.rect;
                                        house::target(ui.ctx(), &format!("settings:backups:damaged:{short}"), r);
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let del = ui.add_enabled(!self.busy, house::link("Delete"));
                                        house::target(ui.ctx(), &format!("settings:backups:delete:{short}"), del.rect);
                                        if del.clicked() {
                                            ask_delete = Some(id.clone());
                                        }
                                        let armed = self.backup_armed.as_deref() == Some(id.as_str());
                                        let r = ui.add_enabled(!unreadable, house::link(if armed { "Click again to restore" } else { "Restore" }));
                                        house::target(ui.ctx(), &format!("settings:backups:restore:{short}"), r.rect);
                                        if r.clicked() {
                                            if armed {
                                                restore = Some(id.clone());
                                            } else {
                                                self.backup_armed = Some(id.clone());
                                            }
                                        }
                                    });
                                });
                                if self.backup_delete_ask.as_deref() == Some(id.as_str()) {
                                    let size = self.backup_frees.as_ref().filter(|(i, _)| *i == id).map(|(_, s)| s.clone());
                                    let mut safe = match size {
                                        Some(s) => format!(
                                            "Frees about {s} (files only this backup holds). Your other backups are not affected. This can't be undone."
                                        ),
                                        None => "Working out the size\u{2026} Your other backups are not affected. This can't be undone.".to_string(),
                                    };
                                    if l.len() == 1 {
                                        safe = format!("This is your only backup. {safe}");
                                    }
                                    let t = format!("settings:backups:delete-ask:{short}");
                                    let question = format!("Delete the backup from {when}?");
                                    match ui.add_enabled_ui(!self.busy, |ui| house::confirm_inline(ui, &t, &question, &safe, "Delete")).inner {
                                        Some(true) => delete = Some(id.clone()),
                                        Some(false) => cancel_delete = true,
                                        None => {}
                                    }
                                }
                            }
                            let r = ui.scope(|ui| house::note(ui, BACKUP_DELETE_NOTE)).response.rect;
                            house::target(ctx, "settings:backups:note", r);
                        }
                    }
                    if self.backup_folder_damaged {
                        if self.backup_fresh_ask {
                            let answer = ui
                                .add_enabled_ui(!self.busy, |ui| {
                                    house::confirm_inline(
                                        ui,
                                        "settings:backups:fresh-ask",
                                        "Start new backups in this folder?",
                                        "The unreadable backup files there are removed. The same recovery key opens the new backups.",
                                        "Start new backups",
                                    )
                                })
                                .inner;
                            match answer {
                                Some(true) => fresh_now = true,
                                Some(false) => self.backup_fresh_ask = false,
                                None => {}
                            }
                        } else {
                            let r = ui.add_enabled(!self.busy, house::link("Start new backups here"));
                            house::target(ctx, "settings:backups:fresh", r.rect);
                            if r.clicked() {
                                self.backup_fresh_ask = true;
                            }
                        }
                    }
                }
            });
            self.messages(ui);
            let can_run = set_up && enabled;
            let labels: &[&str] = if can_run {
                &["Close", "Back up now", "Save"]
            } else if set_up {
                &["Close", "Save"]
            } else {
                &["Cancel", "Set up backups"]
            };
            match house::actions(ui, labels) {
                Some(0) => cancel = true,
                Some(1) if can_run => now = true,
                Some(_) => save = true,
                None => {}
            }
        });
        if close || cancel || starbase_design::typing::escape_pressed(ctx) {
            self.dialog = Dialog::None;
            self.backup_key = None;
        } else if self.busy {
            // One request at a time.
        } else if let Some(enabled) = master {
            self.busy = true;
            self.error = None;
            let version = self.backup.as_ref().and_then(|b| b["version"].as_str()).map(str::to_string);
            call_if(&self.inbox, ctx, Method::Post, "api/backup", Some(json!({"enabled": enabled})), version, |v| {
                Reply::BackupEnabled(v["enabled"].as_bool() == Some(true))
            });
        } else if save {
            self.busy = true;
            self.error = None;
            let mut body = json!({ "to": self.backup_to.trim(), "on": self.backup_on, "hour": self.backup_hour });
            if self.backup_has_old && !self.backup_old_key.trim().is_empty() {
                body["key"] = json!(self.backup_old_key.trim());
            }
            let version = self.backup.as_ref().and_then(|b| b["version"].as_str()).map(str::to_string);
            call_if(&self.inbox, ctx, Method::Post, "api/backup", Some(body), version, |v| {
                Reply::BackupDone(match v["result"].as_str() {
                    Some("made") => "Backups are set up. Now keep a copy of the recovery key (below) somewhere else.".into(),
                    Some("found") => "Found the backups in that folder; they'll carry on there.".into(),
                    _ => "Saved.".into(),
                })
            });
        } else if now {
            self.busy = true;
            self.error = None;
            self.backup_polled = 0.0;
            call(&self.inbox, ctx, Method::Post, "api/backup/run", None, |_| Reply::BackupDone("Backup started.".into()));
        } else if let Some(id) = restore {
            self.busy = true;
            self.error = None;
            self.backup_armed = None;
            self.done = Some("Restoring…".into());
            let mut body = json!({ "id": id });
            if let Some((_, Some(w))) = whose.get(self.backup_whose) {
                body["whose"] = json!(w);
            }
            call(&self.inbox, ctx, Method::Post, "api/backup/restore", Some(body), |v| {
                let mut said =
                    format!("Copied {} files into the folder \"{}\".", v["files"].as_u64().unwrap_or(0), v["folder"].as_str().unwrap_or(""));
                // Card 212: files whose backup pieces were deleted outside Starbase are named.
                let left = v["skipped_count"].as_u64().unwrap_or(0);
                if left > 0 {
                    let names: Vec<&str> = v["skipped"].as_array().into_iter().flatten().filter_map(|n| n.as_str()).collect();
                    let more = if left as usize > names.len() { ", \u{2026}" } else { "" };
                    said.push_str(&format!(
                        " {left} {} couldn't be restored because their backup pieces were deleted: {}{more}",
                        if left == 1 { "file" } else { "files" },
                        names.join(", ")
                    ));
                }
                Reply::BackupDone(said)
            });
        } else if let Some(id) = ask_delete {
            self.backup_delete_ask = Some(id.clone());
            self.backup_frees = None;
            call(&self.inbox, ctx, Method::Post, "api/backup/frees", Some(json!({ "id": id })), move |v| {
                Reply::BackupFrees(id, v["size"].as_str().unwrap_or("").to_string())
            });
        } else if cancel_delete {
            self.backup_delete_ask = None;
        } else if let Some(id) = delete {
            self.busy = true;
            self.error = None;
            self.backup_delete_ask = None;
            call(&self.inbox, ctx, Method::Delete, &format!("api/backup/{id}"), None, |v| {
                Reply::BackupDone(format!("Backup deleted: {} freed.", v["size"].as_str().unwrap_or("")))
            });
        } else if fresh_now {
            self.busy = true;
            self.error = None;
            self.backup_fresh_ask = false;
            self.backup_folder_damaged = false;
            call(&self.inbox, ctx, Method::Post, "api/backup/fresh", None, |_| {
                Reply::BackupDone("New backups were started in that folder; the next backup fills it.".into())
            });
        } else if let Some((path, included)) = folder_switch {
            self.busy = true;
            self.error = None;
            call(&self.inbox, ctx, Method::Post, "api/backup/folder", Some(json!({ "path": path, "included": included })), move |_| {
                Reply::BackupDone(if included {
                    "That folder is now in the backups.".into()
                } else {
                    "That folder is now left out of the backups.".into()
                })
            });
        } else if show_key {
            call(&self.inbox, ctx, Method::Get, "api/backup/key", None, |v| Reply::BackupKey(v["key"].as_str().unwrap_or("").to_string()));
        }
    }

    /// After a change of folder: "Starbase is restarting…" until the server answers again
    /// (checked once a second), then the page starts again.
    fn restarting_ui(&mut self, ctx: &egui::Context) {
        let Some(since) = self.restarting else { return };
        let now = ctx.input(|i| i.time);
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        if now - since > 1.5 && now - self.polled > 1.0 {
            self.polled = now;
            wasm_bindgen_futures::spawn_local(async {
                if matches!(fetch(Method::Get, "api/info", None, None).await, Ok((200, _, _))) {
                    reload();
                }
            });
        }
        house::dialog(ctx, "starsheets_restarting", 360.0, "Moving to the new folder", None, |ui| {
            house::text(ui, "Starbase is restarting in its new folder. This page starts again by itself in a few seconds.");
        });
    }

    /// The sign-in box is a real HTML form (index.html) so password managers can fill it; the
    /// form signs in itself and reloads the page. Here: show it, hide it, and follow its
    /// "Create an account" link.
    fn sign_in_dom(&mut self, ctx: &egui::Context) {
        let want = self.dialog == Dialog::SignIn;
        let Some(w) = web_sys::window() else { return };
        if want != self.dom_sign_in {
            self.dom_sign_in = want;
            self.box_kept = false;
            if let Some(f) = js_sys::Reflect::get(&w, &"__ssSignIn".into()).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok()) {
                let sso = self.sso.as_ref().map_or(wasm_bindgen::JsValue::NULL, |s| json!({ "label": s.label, "only": s.only }).to_string().into());
                let _ = f.call3(&w, &want.into(), &self.signup.into(), &sso);
            }
        }
        if want {
            let keeps = starbase_design::page_person::current().is_some() && holds_unsaved();
            self.box_kept |= keeps;
            self.box_keeps(keeps, None);
        }
        if want && js_sys::Reflect::get(&w, &"__ssWantSignUp".into()).is_ok_and(|v| v.is_truthy()) {
            let _ = js_sys::Reflect::set(&w, &"__ssWantSignUp".into(), &false.into());
            self.open(Dialog::SignUp);
            ctx.request_repaint();
        }
    }

    /// Making your own account (only offered when the owner allows sign-up).
    fn sign_up(&mut self, ctx: &egui::Context) {
        let mut go = false;
        let mut back = false;
        house::dialog(ctx, "starsheets_sign_up", 400.0, "Create an account", None, |ui| {
            house::label(ui, "Your name", "What other people see next to your cursor.");
            let r = Self::field(ui, &mut self.name, "Name", false);
            self.first(&r);
            ui.add_space(house::S);
            house::label(ui, "Username and password", "For signing in. The username is letters and numbers.");
            Self::field(ui, &mut self.username, "Username", false);
            ui.add_space(house::S);
            Self::field(ui, &mut self.password, "Password (8 characters or more)", true);
            ui.add_space(house::S);
            let r = Self::field(ui, &mut self.password2, "Password again", true);
            go |= Self::enter(ui, &r);
            if self.signup_code {
                house::gap(ui);
                house::label(ui, "Sign-up code", "The person who runs this server gives you this.");
                let r = Self::field(ui, &mut self.code, "Sign-up code", false);
                go |= Self::enter(ui, &r);
            }
            self.messages(ui);
            if ui.add(house::link("Already have an account? Sign in")).clicked() {
                back = true;
            }
            go |= house::actions(ui, &["Create account"]).is_some();
        });
        if back {
            self.open(Dialog::SignIn);
        } else if go && !self.busy {
            if self.password != self.password2 {
                self.error = Some("The two passwords are different.".into());
                return;
            }
            self.busy = true;
            self.error = None;
            let body = json!({ "code": self.code.trim(), "name": self.name, "username": self.username, "password": self.password });
            call(&self.inbox, ctx, Method::Post, "api/signup", Some(body), |_| Reply::SignedIn);
        }
    }

    fn setup(&mut self, ctx: &egui::Context) {
        let mut go = false;
        let mut choose = false;
        house::dialog(ctx, "starsheets_setup", 400.0, "Welcome to Starbase", None, |ui| {
            house::note(ui, "This server has no accounts yet. Make yours: you'll be its owner and can add other people afterwards.");
            house::note(
                ui,
                "The setup code is printed in the server's log when it starts (with Docker: docker logs followed by the container's name). If the server was started with STARBASE_PASSWORD (or the older STARSHEETS_PASSWORD), that is the code.",
            );
            if let Some(sso) = self.sso.as_ref().filter(|s| s.owner_group) {
                house::note(ui, "Or, if you are in the owner group at your sign-in service, sign in with it: you become the owner.");
                if ui.add(house::secondary(&sso.label)).clicked() {
                    go_sso_login();
                }
            }
            house::gap(ui);
            house::label(ui, "Setup code", "");
            let r = Self::field(ui, &mut self.code, "From the server's log", false);
            self.first(&r);
            // With the code typed, ask again for the folders files could be kept in.
            let code = self.code.trim().to_string();
            if code.len() >= 10 && code != self.storage_code {
                self.storage_code = code.clone();
                let url = format!("api/storage?code={}", crate::files::enc(&code));
                call(&self.inbox, ctx, Method::Get, &url, None, Reply::Storage);
            }
            house::gap(ui);
            house::label(ui, "Your name", "What other people see next to your cursor.");
            Self::field(ui, &mut self.name, "Name", false);
            ui.add_space(house::S);
            house::label(ui, "Username and password", "For signing in. The username is letters and numbers.");
            Self::field(ui, &mut self.username, "Username", false);
            ui.add_space(house::S);
            Self::field(ui, &mut self.password, "Password (8 characters or more)", true);
            ui.add_space(house::S);
            let r = Self::field(ui, &mut self.password2, "Password again", true);
            go |= Self::enter(ui, &r);
            // Where files go: the server's own folder, or a folder inside it (the shared picker).
            if self.storage.as_ref().is_some_and(|v| !storage_folders(v, "folders").is_empty()) {
                house::gap(ui);
                house::label(
                    ui,
                    "Where to keep files",
                    "Your spreadsheets are saved here. You can change it later (your avatar › Where files are kept).",
                );
                let pick = self.storage_pick.clone().unwrap_or_default();
                ui.horizontal(|ui| {
                    house::text(ui, &if pick.is_empty() { "The top folder".to_string() } else { pick.replace('/', " › ") });
                    let r = ui.add(house::secondary("Choose folder…"));
                    house::target(ctx, "setup:storage:choose", r.rect);
                    if r.clicked() {
                        choose = true;
                    }
                });
            }
            self.messages(ui);
            go |= house::actions(ui, &["Create account"]).is_some();
        });
        if choose {
            self.open_storage_picker("setup:storage");
        }
        let open = self.storage_picker.is_some();
        self.storage_picker_ui(ctx);
        if open {
            return;
        }
        if go && !self.busy {
            if self.password != self.password2 {
                self.error = Some("The two passwords are different.".into());
                return;
            }
            self.busy = true;
            self.error = None;
            let body = json!({ "code": self.code.trim(), "name": self.name, "username": self.username, "password": self.password });
            call(&self.inbox, ctx, Method::Post, "api/setup", Some(body), |_| Reply::SetUp);
        }
    }

    fn profile(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let mut cancel = false;
        let mut go = false;
        house::dialog(ctx, "starsheets_profile", 380.0, starbase_design::account::PROFILE, Some(&mut close), |ui| {
            // Card 215: the picture first (change or remove it in the picture editor), then the
            // name, then the colour (picked for you; still used for live cursors, tracked changes,
            // comments, history dots and the letter when there is no picture).
            if let Some(m) = me() {
                ui.vertical_centered(|ui| {
                    let pic = crate::avatar::picture(ui.ctx(), &m.username);
                    let big = starbase_design::account::avatar(ui, &self.name, &self.colour, pic.as_ref(), 72.0);
                    house::target(ui.ctx(), "profile:picture", big.rect);
                    ui.add_space(house::XS);
                    let r = ui.add(house::secondary("Change picture…"));
                    house::target(ui.ctx(), "profile:change-picture", r.rect);
                    if r.clicked() {
                        crate::avatar::open();
                    }
                });
                house::gap(ui);
            }
            house::label(ui, "Name", "Shown next to your cursor and on your avatar.");
            let r = Self::field(ui, &mut self.name, "Name", false);
            self.first(&r);
            go |= Self::enter(ui, &r);
            house::gap(ui);
            house::label(ui, "Colour", "Picked for you. Used for your cursor, tracked changes and comments.");
            ui.horizontal_wrapped(|ui| {
                for c in &COLOURS.map(starbase_design::people::css) {
                    let picked = self.colour.eq_ignore_ascii_case(c);
                    let (rect, r) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                    ui.painter().circle_filled(rect.center(), 12.0, parse_colour(c));
                    if picked {
                        ui.painter().circle_stroke(rect.center(), 13.5, egui::Stroke::new(2.0, theme::text()));
                    }
                    if r.clicked() {
                        self.colour = c.to_string();
                    }
                }
            });
            if let Some(sso) = self.sso.clone() {
                house::gap(ui);
                if sso.linked && sso.password {
                    house::label(ui, "Single sign-on", "Your account is linked to your sign-in at the sign-in service.");
                    if ui.add(house::link("Unlink")).clicked() {
                        ctx.data_mut(|m| m.insert_temp(egui::Id::unique(REQUEST), "sso-unlink".to_string()));
                    }
                } else if sso.linked {
                    // Made through single sign-on: no password, so it can't simply be unlinked.
                    // Setting a password or linking a different sign-in needs a fresh sign-in
                    // there (the server checks: api/oidc/login?fresh=1, then 10 minutes).
                    house::label(
                        ui,
                        "Single sign-on",
                        "Your account was made through the sign-in service and has no password here, so you sign in only through it.",
                    );
                    if sso.fresh {
                        house::note(
                            ui,
                            "You've just confirmed who you are. For the next 10 minutes you can set a password (then you can unlink), or link a different sign-in to this account.",
                        );
                        ui.add_space(house::S);
                        let mut link_other = false;
                        ui.horizontal(|ui| {
                            if ui.add(house::secondary("Set a password…")).clicked() {
                                ctx.data_mut(|m| m.insert_temp(egui::Id::unique(REQUEST), "password".to_string()));
                            }
                            link_other = ui.add(house::secondary("Link another sign-in")).clicked();
                        });
                        if link_other && !self.busy {
                            self.busy = true;
                            call(&self.inbox, ctx, Method::Post, "api/oidc/link", Some(json!({ "next": here() })), |v| match v["url"].as_str() {
                                Some(u) => Reply::Go(u.to_string()),
                                None => Reply::Error("The sign-in service couldn't be reached.".into()),
                            });
                        }
                    } else {
                        house::note(
                            ui,
                            "To set a password (then you can unlink) or link a different sign-in, first confirm who you are at the sign-in service.",
                        );
                        ui.add_space(house::S);
                        if ui.add(house::secondary("Confirm who you are")).clicked() {
                            go_fresh_login();
                        }
                    }
                } else {
                    house::label(ui, "Single sign-on", "Link this account to your sign-in at the sign-in service, then use it to sign in here.");
                    if sso.password {
                        Self::field(ui, &mut self.current, "Your password here (to link)", true);
                        ui.add_space(house::S);
                    }
                    if ui.add(house::secondary(&sso.label)).clicked() && !self.busy {
                        self.busy = true;
                        let body = json!({ "current_password": self.current, "next": here() });
                        call(&self.inbox, ctx, Method::Post, "api/oidc/link", Some(body), |v| match v["url"].as_str() {
                            Some(u) => Reply::Go(u.to_string()),
                            None => Reply::Error("The sign-in service couldn't be reached.".into()),
                        });
                    }
                }
            }
            self.messages(ui);
            match house::actions(ui, &["Cancel", "Save"]) {
                Some(0) => cancel = true,
                Some(_) => go = true,
                None => {}
            }
        });
        if close || cancel || starbase_design::typing::escape_pressed(ctx) {
            self.dialog = Dialog::None;
        } else if go && !self.busy {
            self.busy = true;
            let version = me().map(|m| m.version).filter(|v| !v.is_empty());
            call_if(&self.inbox, ctx, Method::Post, "api/me", Some(json!({ "name": self.name, "colour": self.colour })), version, |v| match me_from(
                &v["user"],
            ) {
                Some(me) => Reply::Saved(me),
                None => Reply::Error("Couldn't save.".into()),
            });
        }
    }

    /// "Two-step sign-in": turn on (QR code, confirm with a code, backup codes) or off (needs a code).
    fn two_step_ui(&mut self, ctx: &egui::Context, section: Option<&mut Ui>) {
        let mut close = false;
        let in_section = section.is_some();
        let mut action = 0; // 1 = ask for a QR code, 2 = confirm, 3 = turn off
        in_frame(ctx, section, "starsheets_twostep", 400.0, "Two-step sign-in", "verified_user", &mut close, |ui| {
            if let Some(codes) = self.ts_codes.clone() {
                house::note(
                    ui,
                    "Two-step sign-in is on. Keep these backup codes somewhere safe: each works once if you lose your phone. They are shown only now.",
                );
                ui.add_space(house::S);
                for c in &codes {
                    ui.label(RichText::new(c).monospace().size(house::BODY).color(theme::text()));
                }
                ui.add_space(house::S);
                let done = ui.add(house::secondary("Done"));
                house::target(ui.ctx(), "2fa:done", done.rect);
                if done.clicked() {
                    self.ts_codes = None;
                }
                return;
            }
            match (self.ts_on, self.ts_setup.clone()) {
                (None, _) => house::note(ui, "Checking two-step sign-in…"),
                (Some(false), None) => {
                    house::note(
                        ui,
                        "Ask for a 6-digit code from an authenticator app (on your phone) every time you sign in, as well as your password.",
                    );
                    ui.add_space(house::S);
                    let on = ui.add(house::primary("Turn on"));
                    house::target(ui.ctx(), "2fa:turn-on", on.rect);
                    if on.clicked() {
                        action = 1;
                    }
                }
                (Some(false), Some(setup)) => {
                    house::note(ui, "1. Scan this with your authenticator app, or type the secret into it.");
                    let rows: Vec<&str> = setup["qr"].as_array().into_iter().flatten().filter_map(Json::as_str).collect();
                    let n = rows.len().max(1) as f32;
                    let cell = (220.0 / n).max(2.0);
                    let quiet = cell * 2.0;
                    let (rect, _) = ui.allocate_exact_size(vec2(n * cell + 2.0 * quiet, n * cell + 2.0 * quiet), Sense::hover());
                    ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
                    for (y, row) in rows.iter().enumerate() {
                        for (x, c) in row.chars().enumerate() {
                            if c == '1' {
                                let min = rect.min + vec2(quiet + x as f32 * cell, quiet + y as f32 * cell);
                                ui.painter().rect_filled(egui::Rect::from_min_size(min, vec2(cell, cell)), 0.0, Color32::BLACK);
                            }
                        }
                    }
                    ui.add_space(house::XS);
                    ui.label(RichText::new(setup["secret"].as_str().unwrap_or("")).monospace().size(house::NOTE).color(theme::text()));
                    ui.add_space(house::S);
                    house::note(ui, "2. Type the 6-digit code it shows.");
                    let r = Self::field(ui, &mut self.code, "6-digit code", false);
                    self.first(&r);
                    house::target(ui.ctx(), "2fa:code", r.rect);
                    let confirm = ui.add(house::primary("Confirm and turn on"));
                    house::target(ui.ctx(), "2fa:confirm", confirm.rect);
                    if Self::enter(ui, &r) || confirm.clicked() {
                        action = 2;
                    }
                }
                (Some(true), _) => {
                    house::note(ui, "Two-step sign-in is on. To turn it off, type a code from your app (or a backup code).");
                    let r = Self::field(ui, &mut self.code, "Code", false);
                    self.first(&r);
                    house::target(ui.ctx(), "2fa:code", r.rect);
                    let off = ui.add(house::secondary("Turn off"));
                    house::target(ui.ctx(), "2fa:turn-off", off.rect);
                    if Self::enter(ui, &r) || off.clicked() {
                        action = 3;
                    }
                }
            }
            if !in_section {
                self.messages(ui);
            }
        });
        if close {
            self.dialog = Dialog::None;
        } else if action != 0 && !self.busy {
            self.busy = true;
            self.error = None;
            match action {
                1 => call(&self.inbox, ctx, Method::Post, "api/me/2fa/start", Some(json!({})), Reply::TwoStepSetup),
                2 => call(&self.inbox, ctx, Method::Post, "api/me/2fa/on", Some(json!({ "code": self.code })), |v| {
                    Reply::TwoStepCodes(v["backup_codes"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_string)).collect())
                }),
                _ => call(&self.inbox, ctx, Method::Post, "api/me/2fa/off", Some(json!({ "code": self.code })), |_| Reply::TwoStepState(false)),
            }
        }
    }

    fn change_password(&mut self, ctx: &egui::Context, section: Option<&mut Ui>) {
        let mut close = false;
        let in_section = section.is_some();
        let mut cancel = false;
        let mut go = false;
        // An account made through single sign-on sets its first password: there is no current
        // one to type (the server wants a fresh sign-in at the provider instead).
        let first = !HAS_PASSWORD.with(|p| *p.borrow());
        let title = if first { "Set a password" } else { "Change password" };
        let head = if first { "Set a password" } else { "Password" };
        let title = if in_section { head } else { title };
        in_frame(ctx, section, "starsheets_password", 380.0, title, "key", &mut close, |ui| {
            if !first {
                let r = Self::field(ui, &mut self.current, "Current password", true);
                self.first(&r);
                ui.add_space(house::S);
            }
            let r = Self::field(ui, &mut self.password, "New password (8 characters or more)", true);
            if first {
                self.first(&r);
            }
            ui.add_space(house::S);
            let r = Self::field(ui, &mut self.password2, "New password again", true);
            go |= Self::enter(ui, &r);
            house::note(
                ui,
                if first {
                    "Then you can also sign in here with your username and this password, and unlink single sign-on if you want to."
                } else {
                    "You'll stay signed in here; other devices will need the new password."
                },
            );
            if in_section {
                // One window: its messages show once at the bottom; no Cancel (✕ closes it).
                if house::actions(ui, &[if first { "Set password" } else { "Save" }]).is_some() {
                    go = true;
                }
            } else {
                self.messages(ui);
                match house::actions(ui, &["Cancel", title]) {
                    Some(0) => cancel = true,
                    Some(_) => go = true,
                    None => {}
                }
            }
        });
        if close || cancel {
            self.dialog = Dialog::None;
        } else if go && !self.busy {
            if self.password != self.password2 {
                self.error = Some("The two new passwords are different.".into());
                return;
            }
            self.busy = true;
            let body =
                if first { json!({ "password": self.password }) } else { json!({ "current_password": self.current, "password": self.password }) };
            call(&self.inbox, ctx, Method::Post, "api/me", Some(body), move |v| match me_from(&v["user"]) {
                // The first password: the page starts again, now knowing the account has one.
                Some(_) if first => Reply::Reload,
                Some(me) => Reply::Saved(me),
                None => Reply::Error("Couldn't change the password.".into()),
            });
        }
    }

    /// "Sign-in and security" (card 215): the password, two-step and devices windows' own content
    /// as three sections of one window, their messages once at the bottom.
    fn security_ui(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let tall = (ctx.content_rect().height() - 160.0).max(240.0);
        // Inside a Modal the space below the window's last position caps a scroll box, so after a
        // change (Turn on) it collapsed to ~300 px and hid Two-step and Your devices. Reserve the
        // height outright: last frame's content height, at most the screen's room.
        let hid = egui::Id::unique("starsheets_security_content_h");
        let want = ctx.data(|d| d.get_temp::<f32>(hid)).unwrap_or(tall).min(tall);
        house::dialog(ctx, "starsheets_security", 560.0, "Sign-in and security", Some(&mut close), |ui| {
            let w = ui.available_width();
            let out = ui
                .allocate_ui(egui::vec2(w, want), |ui| {
                    ui.set_min_height(want);
                    egui::ScrollArea::vertical().max_height(want).min_scrolled_height(want).auto_shrink([false, true]).show(ui, |ui| {
                        let r = ui.scope(|ui| self.change_password(ctx, Some(ui))).response;
                        house::target(ui.ctx(), "security:password", r.rect);
                        house::gap(ui);
                        ui.separator();
                        let r = ui.scope(|ui| self.two_step_ui(ctx, Some(ui))).response;
                        house::target(ui.ctx(), "security:twostep", r.rect);
                        house::gap(ui);
                        ui.separator();
                        let r = ui.scope(|ui| self.devices_ui(ctx, Some(ui))).response;
                        house::target(ui.ctx(), "security:devices", r.rect);
                        self.messages(ui);
                    })
                })
                .inner;
            // The scroll box's visible corners, so scripts click only what a person can see (and
            // wheel-scroll the rest into view first, like a person would).
            let view = out.inner_rect;
            house::target(ui.ctx(), "security:view:min", egui::Rect::from_center_size(view.min, egui::Vec2::splat(1.0)));
            house::target(ui.ctx(), "security:view:max", egui::Rect::from_center_size(view.max, egui::Vec2::splat(1.0)));
            ui.ctx().data_mut(|d| d.insert_temp(hid, out.content_size.y.max(120.0)));
        });
        // Escape closes it, like every other account window (Settings, People).
        if (close || starbase_design::typing::escape_pressed(ctx)) && self.dialog == Dialog::Security {
            self.dialog = Dialog::None;
        }
    }

    fn load_devices(&mut self, ctx: &egui::Context) {
        self.devices = None;
        let url = if self.devices_of.is_empty() {
            "api/devices".to_string()
        } else {
            format!("api/devices?username={}", crate::files::enc(&self.devices_of))
        };
        call(&self.inbox, ctx, Method::Get, &url, None, |v| Reply::Devices(v.as_array().cloned().unwrap_or_default()));
    }

    /// Your devices: the desktop apps connected to your account ("Connect to a server…" in
    /// Starbase Sheets and Docs), when each was last used, and Remove (it stops working at once).
    fn devices_ui(&mut self, ctx: &egui::Context, section: Option<&mut Ui>) {
        let mut close = false;
        let in_section = section.is_some();
        let mut done = false;
        let mut remove = None;
        let mine = self.devices_of.is_empty();
        let title = if mine { "Your devices".to_string() } else { format!("{}'s devices", self.devices_of) };
        let now = js_sys::Date::now() / 1000.0;
        in_frame(ctx, section, "starsheets_devices", 440.0, &title, "devices", &mut close, |ui| {
            house::note(
                ui,
                if mine {
                    "Desktop apps connected to your account. Remove one you no longer use, or don't recognise: it stops working at once."
                } else {
                    "Desktop apps connected to this account. Removing one stops it working at once."
                },
            );
            house::gap(ui);
            match &self.devices {
                None => house::note(ui, "Loading…"),
                Some(list) if list.is_empty() => {
                    house::note(ui, "None. Connect one from Starbase Sheets or Docs on your computer: Connect to a server…")
                }
                Some(list) => {
                    for d in list.clone() {
                        let id = d["id"].as_str().unwrap_or("").to_string();
                        let name = d["name"].as_str().unwrap_or("A desktop app");
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(name).size(house::BODY).color(theme::text()));
                                let used = d["used"].as_f64().map_or_else(String::new, |t| ago(now - t));
                                let this = if d["current"].as_bool() == Some(true) { " · this app" } else { "" };
                                house::note(ui, &format!("Last used {used}{this}"));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let armed = self.device_armed.as_deref() == Some(id.as_str());
                                let rm = ui.add(house::link(if armed { "Click again to remove" } else { "Remove" }));
                                // By the device's name, so a script picks the right row (and scrolls to it).
                                house::target(ctx, &format!("devices:remove:{name}"), rm.rect);
                                if rm.clicked() {
                                    if armed {
                                        remove = Some((id.clone(), d["name"].as_str().unwrap_or("").to_string()));
                                    } else {
                                        self.device_armed = Some(id.clone());
                                    }
                                }
                            });
                        });
                        ui.add_space(house::XS);
                    }
                }
            }
            if !in_section {
                self.messages(ui);
                if house::actions(ui, &["Close"]).is_some() {
                    done = true;
                }
            }
        });
        if close || done {
            self.dialog = Dialog::None;
        } else if let Some((id, name)) = remove {
            self.device_armed = None;
            let mut url = format!("api/devices?id={}", crate::files::enc(&id));
            if !mine {
                url.push_str(&format!("&username={}", crate::files::enc(&self.devices_of)));
            }
            call(&self.inbox, ctx, Method::Delete, &url, None, move |_| Reply::DeviceGone(format!("Removed {name}.")));
        }
    }

    fn people(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let mut cancel = false;
        let mut add = false;
        let mut remove = None;
        let mut unlink: Option<String> = None;
        let mut two_off: Option<String> = None;
        let mut devices_of = None;
        let me = me().unwrap_or_default();
        house::dialog(ctx, "starsheets_people", 460.0, "People", Some(&mut close), |ui| {
            house::note(ui, "Everyone with an account on this server. Each person sees only their own files and the ones shared with them.");
            house::gap(ui);
            for Person { me: p, link: linked, password, two_step } in self.people.clone() {
                ui.horizontal(|ui| {
                    crate::avatar::show(ui, &p.username, &p.name, &p.colour, 28.0);
                    ui.add_space(house::S);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&p.name).size(house::BODY).color(theme::text()));
                        ui.horizontal(|ui| {
                            house::note(ui, &if p.owner { format!("{} · owner", p.username) } else { p.username.clone() });
                            if ui.add(house::link("Devices")).on_hover_text("The desktop apps connected to this account").clicked() {
                                devices_of = Some(p.username.clone());
                            }
                        });
                        if two_step {
                            ui.horizontal(|ui| {
                                house::note(ui, "Two-step sign-in is on");
                                if p.username != me.username {
                                    let off = ui.add(house::link("Turn off")).on_hover_text("For someone who lost their phone");
                                    house::target(ctx, &format!("people:2fa-off:{}", p.username), off.rect);
                                    if off.clicked() {
                                        two_off = Some(p.username.clone());
                                    }
                                }
                            });
                        }
                        if let Some((shown, ids)) = &linked {
                            ui.horizontal(|ui| {
                                house::note_with_tip(ui, &format!("Single sign-on: {shown}"), ids);
                                // No password: removing the link would lock them out (the
                                // server refuses); a password set here removes it instead.
                                if password {
                                    if ui.add(house::link("Remove link")).clicked() {
                                        unlink = Some(p.username.clone());
                                    }
                                } else {
                                    house::note_with_tip(
                                        ui,
                                        "· no password",
                                        "They sign in only through single sign-on, so the link stays until they set a password themselves (their picture › Sign-in and security).",
                                    );
                                }
                            });
                        }
                    });
                    if !p.owner && p.username != me.username {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let armed = self.remove_armed.as_deref() == Some(p.username.as_str());
                            if ui.add(house::link(if armed { "Click again to remove" } else { "Remove" })).clicked() {
                                if armed {
                                    remove = Some(p.username.clone());
                                } else {
                                    self.remove_armed = Some(p.username.clone());
                                }
                            }
                        });
                    }
                });
                ui.add_space(house::XS);
            }
            house::gap(ui);
            if ui.add(house::link("Server settings…")).clicked() {
                let _ = request(ctx, "server-settings");
            }
            house::gap(ui);
            house::label(ui, "Add someone", "Give them their username and this password; they can change the password after signing in.");
            Self::field(ui, &mut self.name, "Their name", false);
            ui.add_space(house::S);
            Self::field(ui, &mut self.username, "Username", false);
            ui.add_space(house::S);
            Self::field(ui, &mut self.password, "Password for them (8 characters or more)", false);
            self.messages(ui);
            match house::actions(ui, &["Close", "Add"]) {
                Some(0) => cancel = true,
                Some(_) => add = true,
                None => {}
            }
        });
        if let Some(who) = devices_of {
            self.open(Dialog::Devices);
            self.devices_of = who;
            self.load_devices(ctx);
        } else if close || cancel {
            self.dialog = Dialog::None;
        } else if add && !self.busy {
            self.busy = true;
            let who = self.username.clone();
            call(
                &self.inbox,
                ctx,
                Method::Post,
                "api/users",
                Some(json!({ "name": self.name, "username": self.username, "password": self.password })),
                move |_| Reply::Done(format!("Added {who}.")),
            );
        } else if let Some(who) = remove {
            self.remove_armed = None;
            let url = format!("api/users?username={}", crate::files::enc(&who));
            call(&self.inbox, ctx, Method::Delete, &url, None, move |_| Reply::Done(format!("Removed {who}.")));
        } else if let Some(who) = two_off {
            let url = format!("api/users/2fa?username={}", crate::files::enc(&who));
            call(&self.inbox, ctx, Method::Delete, &url, None, move |_| Reply::Done(format!("Turned off {who}'s two-step sign-in.")));
        } else if let Some(who) = unlink {
            let url = format!("api/users/sso?username={}", crate::files::enc(&who));
            call(&self.inbox, ctx, Method::Delete, &url, None, move |_| Reply::Done(format!("Removed {who}'s single sign-on link.")));
        }
    }
}

/// A list of folder paths from the server's api/storage reply (`key`: "folders" or "has_files").
/// What a Settings > Folders row shows (card 139): the name (its label, else the folder's own
/// name) and the grey second line (where it is, or why it can't be reached).
#[derive(Debug, PartialEq)]
struct FolderRow {
    name: String,
    detail: String,
}

impl FolderRow {
    fn new(username: &str, path: &str, label: &str, available: bool) -> Self {
        let place = crate::folderlist::show_path(username, path);
        let name = if !label.is_empty() { label.to_string() } else { place.rsplit(" \u{203a} ").next().unwrap_or(&place).to_string() };
        let detail = if !available {
            "Can't use this folder: it was moved, its drive is not connected, or it is not one of your folders".to_string()
        } else if place == name {
            String::new()
        } else {
            place
        };
        FolderRow { name, detail }
    }
}

fn storage_folders(v: &Json, key: &str) -> Vec<String> {
    v[key].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect()
}

/// Whether folder `f` ("" = the top) already holds Starbase files.
fn storage_has_files(v: &Json, f: &str) -> bool {
    if f.is_empty() { v["top_has_files"].as_bool().unwrap_or(false) } else { storage_folders(v, "has_files").iter().any(|h| h == f) }
}

/// The folders inside `at` for the storage picker, with "in use" / "has Starbase files" as dim
/// notes. The server's list is flat (every folder it can reach), so it is answered here.
fn storage_children(v: &Json, at: &str) -> (Vec<crate::folderpick::Folder>, Option<String>) {
    let all = storage_folders(v, "folders");
    let current = v["current"].as_str().unwrap_or("");
    let parent = |f: &str| f.rsplit_once('/').map_or("", |(p, _)| p).to_string();
    let note = |f: &str| {
        if f == current {
            "in use".to_string()
        } else if storage_has_files(v, f) {
            "has Starbase files".to_string()
        } else {
            String::new()
        }
    };
    let mut kids: Vec<crate::folderpick::Folder> = all
        .iter()
        .filter(|f| parent(f) == at)
        .map(|f| crate::folderpick::Folder {
            name: f.rsplit('/').next().unwrap_or(f).to_string(),
            note: note(f),
            inside: all.iter().any(|g| parent(g) == *f),
            blocked: None,
        })
        .collect();
    kids.sort_by_key(|f| f.name.to_lowercase());
    (kids, None)
}

#[cfg(test)]
mod storage_picker_tests {
    use super::{storage_children, storage_has_files};
    use serde_json::json;

    #[test]
    fn children_carry_the_dim_notes() {
        let v = json!({ "current": "data", "folders": ["data", "old", "old/x", "b"], "has_files": ["old"], "top_has_files": true });
        let (kids, here) = storage_children(&v, "");
        let rows: Vec<(&str, &str, bool)> = kids.iter().map(|f| (f.name.as_str(), f.note.as_str(), f.inside)).collect();
        assert_eq!(rows, [("b", "", false), ("data", "in use", false), ("old", "has Starbase files", true)]);
        assert_eq!(here, None);
        assert_eq!(storage_children(&v, "old").0.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["x"]);
        assert!(storage_has_files(&v, "") && storage_has_files(&v, "old") && !storage_has_files(&v, "b"));
    }
}

#[cfg(test)]
mod backup_list_tests {
    use super::{backup_list_failed, backup_list_shown};
    use serde_json::json;

    #[test]
    fn backups_off_with_backups_there_still_lists_them() {
        let one = [json!({ "id": "abc" })];
        assert_eq!(backup_list_shown(false, Some(&one)), "off-list");
        assert_eq!(backup_list_shown(true, Some(&one)), "list");
    }

    #[test]
    fn backups_off_with_a_missing_or_broken_store_just_says_off() {
        // Missing store: the server lists none; broken: the list fails. Either way no error while off.
        assert_eq!(backup_list_shown(false, Some(&[])), "off");
        assert_eq!(backup_list_shown(false, None), "off");
        let got = backup_list_failed(false, "That backup couldn't be read.".into()).unwrap();
        assert!(got.is_empty());
        assert_eq!(backup_list_shown(false, Some(&got)), "off");
        // On: the plain error is shown, and an empty folder is "none".
        assert_eq!(backup_list_failed(true, "x".into()), Err("x".to_string()));
        assert_eq!(backup_list_shown(true, Some(&[])), "none");
        assert_eq!(backup_list_shown(true, None), "loading");
        assert_eq!(super::backups_damaged_line(0), None);
        assert!(super::backups_damaged_line(1).unwrap().contains(" 1 backup can't be fully restored"));
        assert!(super::backups_damaged_line(2).unwrap().contains(" 2 backups can't be fully restored"));
    }
}

#[cfg(test)]
mod settings_tab_tests {
    use serde_json::json;

    #[test]
    fn waiting_choices_show_over_the_server_state() {
        let mut draft = serde_json::Map::new();
        let server = json!({"on": false, "model": "standard", "model_chosen": false, "describe": {"on": false, "have": true}});
        assert_eq!(super::overlay_tags(&server, &draft), server, "nothing waiting: the server's state");
        draft.insert("on".into(), json!(true));
        draft.insert("model".into(), json!("large"));
        draft.insert("describe".into(), json!(true));
        let shown = super::overlay_tags(&server, &draft);
        assert_eq!(shown["on"], json!(true));
        assert_eq!(shown["model"], json!("large"));
        assert_eq!(shown["model_chosen"], json!(true));
        assert_eq!(shown["describe"], json!({"on": true, "have": true}));
        assert_eq!(server["on"], json!(false), "the server's copy is unchanged");
    }

    #[test]
    fn the_test_hook_names_what_waits_for_save() {
        let mut d = super::SettingsDraft::default();
        assert!(d.waiting().is_empty());
        d.scheme = Some(starbase_design::scheme::Scheme::Dark);
        d.faces = Some(true);
        d.tags.insert("describe".into(), json!(true));
        d.preview = Some(false);
        assert_eq!(d.waiting(), ["appearance", "faces", "tags-describe", "link-preview"]);
    }
    #[test]
    fn one_folders_tab_and_no_server_or_storage_tab() {
        assert_eq!(super::settings_labels(true), ["Appearance", "Photos", "Folders", "Backups"]);
        assert_eq!(super::settings_labels(false), ["Appearance", "Photos", "Folders"]);
    }
}

#[cfg(test)]
mod folder_row_tests {
    use super::FolderRow;

    #[test]
    fn removal_warning_names_up_to_three_then_counts() {
        let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            removal_warning(&n(&["Music"]), "media"),
            "Saving will remove \u{201c}Music\u{201d} from the list, because it's inside \u{201c}media\u{201d}. Its files stay where they are."
        );
        assert!(
            removal_warning(&n(&["A", "B"]), "x")
                .starts_with("Saving will remove \u{201c}A\u{201d} and \u{201c}B\u{201d} from the list, because they're")
        );
        assert!(removal_warning(&n(&["A", "B", "C", "D", "E"]), "x").contains("\u{201c}C\u{201d} and 2 more"));
        assert_eq!((list_key("photos-only"), list_key("photos"), list_key("drive")), ("photos_only", "photos", "drive"));
        assert_eq!(entry_name(&json!({"path": "srv/media/Music", "label": ""})), "Music");
        assert_eq!(entry_name(&json!({"path": "x", "label": "Tax 2026"})), "Tax 2026");
    }

    #[test]
    fn name_is_the_label_or_the_last_folder() {
        let r = FolderRow::new("ann", "ann/Documents", "", true);
        assert_eq!(r, FolderRow { name: "Documents".into(), detail: "My files \u{203a} Documents".into() });
        let top = FolderRow::new("ann", "ann", "", true);
        assert_ne!(top.name, top.detail, "a root must not show its name twice");
        let r = FolderRow::new("ann", "shared/Family/Photos", "Family photos", true);
        assert_eq!(r.name, "Family photos");
        assert_eq!(r.detail, "shared \u{203a} Family \u{203a} Photos");
        assert_eq!(FolderRow::new("ann", "ann", "", true).name, "My files");
    }

    #[test]
    fn a_missing_folder_says_why() {
        let r = FolderRow::new("ann", "ann/Old phone", "", false);
        assert_eq!(r.name, "Old phone");
        assert!(r.detail.starts_with("Can't use this folder"));
        assert_eq!(stored_line("/srv/data", "ann"), "Stored on the server in data/ann");
        assert_eq!(stored_line("", "ann"), "Stored on the server in the data folder/ann");
    }
}

#[cfg(test)]
mod removed_word_tests {
    /// Card 116 (James): one word for taking a folder off a list, "Removed", in every list.
    #[test]
    fn every_folder_list_says_removed() {
        let src = include_str!("account.rs");
        assert!(!src.contains(concat!("taken off", " the list.")));
        assert!(src.matches("\"Folder removed.\"").count() >= 3);
    }
}

#[cfg(test)]
mod folders_strip_tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    /// (strip rect, list rect, section-name counts above the list) for a scrolled Folders tab.
    fn strip_names(owner: bool, width: f32) -> (Option<egui::Rect>, egui::Rect, Vec<(String, usize)>) {
        ME.with(|m| *m.borrow_mut() = Some(Me { username: "ada".into(), owner, ..Me::default() }));
        let mut acc = Account::default();
        acc.paths = Some(json!({"drive": [], "photos": []}));
        let mut h = Harness::builder().with_size(egui::vec2(width, 600.0)).build_ui_state(
            |ui, (acc, strip, list): &mut (Account, Option<egui::Rect>, Option<egui::Rect>)| {
                acc.folders_offset = 50.0;
                acc.folders_ui(ui, &ui.ctx().clone());
                *strip = house::target_rect(ui.ctx(), "settings:folders:strip");
                *list = house::target_rect(ui.ctx(), "settings:folders:list");
            },
            (acc, None, None),
        );
        h.run();
        h.run();
        let (strip, list) = (h.state().1, h.state().2.expect("list rect"));
        let counts = ["Your folders", "Server folders", "Storage used"]
            .iter()
            .map(|n| {
                let c = h.query_all_by_label(*n).filter(|node| node.rect().center().y < list.top()).count();
                (n.to_string(), c)
            })
            .collect();
        (strip, list, counts)
    }

    #[test]
    fn each_section_name_shows_once_in_the_strip() {
        for width in [1280.0, 640.0] {
            let (strip, list, owner) = strip_names(true, width);
            assert_eq!(owner.iter().map(|x| x.1).collect::<Vec<_>>(), [1, 1, 1], "owner at {width}: {owner:?}");
            let strip = strip.expect("owner strip");
            // Inside the list column (not past it, over the scroll bar) and clear of the list itself.
            assert!(strip.left() >= list.left() - 0.5 && strip.right() <= list.right() + 0.5, "{width}: strip {strip:?} vs list {list:?}");
            assert!(strip.bottom() <= list.top() + 0.5, "{width}: strip {strip:?} overlaps list {list:?}");
            // A member has nothing to jump to: no strip at all, and no heading shows above the list.
            let (strip, _, user) = strip_names(false, width);
            assert!(strip.is_none(), "member at {width} has a strip");
            assert_eq!(user.iter().map(|x| x.1).collect::<Vec<_>>(), [0, 0, 0], "member at {width}: {user:?}");
        }
    }
}

#[cfg(test)]
mod card170_settings_tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    /// The Folders tab with the inline "Add folder" card for `shown`, after the server's dry run
    /// answered `status` / `reply` (frames S1 and S2). Returns the Folders snapshot.
    fn folders_with_answer(shown: &str, status: u16, reply: Json) -> (Json, Vec<String>, bool) {
        ME.with(|m| *m.borrow_mut() = Some(Me { username: "ada".into(), owner: false, ..Me::default() }));
        let mut acc = Account::default();
        acc.paths =
            Some(json!({"drive": [{"id": "m1", "path": "srv/media/Music", "label": ""}], "photos": [], "photos_mode": "all", "photos_only": []}));
        let answer = Some(PathAnswer::from_reply(status, &reply, "2019"));
        acc.pending = Some(PendingAdd { kind: "drive", id: None, path: "srv/family/2019".into(), shown: shown.into(), seq: 1, answer });
        let mut h = Harness::builder()
            .with_size(egui::vec2(1000.0, 900.0))
            .build_ui_state(|ui, acc: &mut Account| acc.folders_ui(ui, &ui.ctx().clone()), acc);
        h.run();
        h.run();
        let words =
            [shown, "This is already in Folders, inside Family archive.", "Save and remove 1", "Cancel", "Other refusals use the same sentence"]
                .iter()
                .filter(|w| h.query_by_label_contains(w).is_some())
                .map(|w| w.to_string())
                .collect();
        let card = house::target_rect(&h.ctx, "settings:folders:drive:card").is_some();
        (FOLDERS_STATE.with(|s| s.borrow().clone()), words, card)
    }

    #[test]
    fn s1_a_folder_inside_a_listed_one_is_refused_on_the_inline_card() {
        let why = "This is already in Folders, inside Family archive.";
        let (state, words, card) = folders_with_answer("Family archive \u{203a} 2019", 400, json!({"error": why, "inside": "x"}));
        assert!(card, "the card sits inside Settings");
        assert_eq!((state["card"]["tone"].as_str(), state["card"]["text"].as_str()), (Some("refused"), Some(why)), "{state}");
        for w in ["Family archive \u{203a} 2019", why, "Cancel", "Other refusals use the same sentence"] {
            assert!(words.contains(&w.to_string()), "missing {w}: {words:?}");
        }
    }

    #[test]
    fn s2_a_bigger_folder_warns_and_save_says_so() {
        let reply = json!({"error": "x", "would_remove": [{"id": "m1", "path": "srv/media/Music", "label": ""}]});
        let (state, words, card) = folders_with_answer("Family archive \u{203a} 2019", 409, reply);
        assert!(card);
        assert_eq!((state["card"]["tone"].as_str(), state["card"]["removes"].as_u64()), (Some("warning"), Some(1)), "{state}");
        assert_eq!(state["card"]["text"], removal_warning(&["Music".to_string()], "2019").as_str());
        assert!(words.contains(&"Save and remove 1".to_string()), "{words:?}");
        assert!(!words.iter().any(|w| w.starts_with("Other refusals")), "the tip is for refusals only");
    }

    #[test]
    fn dry_run_answers_read_as_fine_refused_or_warning() {
        assert_eq!(PathAnswer::from_reply(200, &json!({"ok": true}), "a"), PathAnswer::Fine);
        assert_eq!(PathAnswer::from_reply(400, &json!({"error": "No."}), "a"), PathAnswer::Refused("No.".into()));
        let w = PathAnswer::from_reply(409, &json!({"would_remove": [{"path": "u/a/b"}, {"path": "u/a/c"}]}), "a");
        assert!(matches!(w, PathAnswer::Warn(_, 2)), "{w:?}");
    }

    #[test]
    fn photos_only_list_shows_its_own_card() {
        ME.with(|m| *m.borrow_mut() = Some(Me { username: "ada".into(), owner: false, ..Me::default() }));
        let mut acc = Account::default();
        acc.paths = Some(json!({"drive": [], "photos": [], "photos_mode": "only", "photos_only": [{"id": "p1", "path": "ada/t/Trip", "label": ""}]}));
        let answer = Some(PathAnswer::from_reply(400, &json!({"error": "This is already in Photos, inside Trip."}), "Day1"));
        acc.pending = Some(PendingAdd {
            kind: "photos-only",
            id: None,
            path: "ada/t/Trip/Day1".into(),
            shown: "My files \u{203a} t \u{203a} Trip \u{203a} Day1".into(),
            seq: 1,
            answer,
        });
        let mut h = Harness::builder()
            .with_size(egui::vec2(960.0, 1400.0))
            .build_ui_state(|ui, acc: &mut Account| acc.photos_look_ui(ui, &ui.ctx().clone()), acc);
        h.run();
        h.run();
        assert!(house::target_rect(&h.ctx, "settings:folders:photos-only:card").is_some());
        assert!(house::target_rect(&h.ctx, "settings:folders:photos:card").is_none(), "only under its own list");
        assert!(h.query_by_label_contains("This is already in Photos, inside Trip.").is_some());
        assert_eq!(PHOTOS_LOOK_STATE.with(|s| s.borrow()["card"]["tone"].clone()), "refused");
    }

    #[test]
    fn s3_photos_look_for_pictures_in_only_these_folders() {
        ME.with(|m| *m.borrow_mut() = Some(Me { username: "ada".into(), owner: false, ..Me::default() }));
        let mut acc = Account::default();
        acc.paths = Some(json!({
            "drive": [], "photos_mode": "only",
            "photos_only": [{"id": "p1", "path": "ada/Pictures", "label": ""}, {"id": "p2", "path": "ada/Phone/Camera uploads", "label": ""}],
            "photos": [{"id": "o1", "path": "srv/family", "label": "Family archive"}],
        }));
        let mut h = Harness::builder()
            .with_size(egui::vec2(960.0, 1400.0))
            .build_ui_state(|ui, acc: &mut Account| acc.photos_look_ui(ui, &ui.ctx().clone()), acc);
        h.run();
        h.run();
        for w in [
            "Look for pictures in",
            "All of My files",
            "Only these folders inside it",
            "Other folders",
            "Pictures",
            "Camera uploads",
            "Family archive",
        ] {
            assert!(h.query_by_label_contains(w).is_some(), "missing {w}");
        }
        let state = PHOTOS_LOOK_STATE.with(|s| s.borrow().clone());
        assert_eq!(state["mode"], "only");
        assert_eq!(state["photos_only"].as_array().map(Vec::len), Some(2), "{state}");
        assert!(house::target_rect(&h.ctx, "settings:photos:look:all").is_some());
    }
}
