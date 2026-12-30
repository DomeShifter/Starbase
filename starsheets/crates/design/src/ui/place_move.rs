//! Card 310: the folder icon beside an editor's title (Sheets, Docs, Slides). One driver for every
//! app (slice 5 lifted it out of Sheets): it holds where the open file is (the reply of
//! `GET api/files/<id>/place`), opens the shared Move flow ([`super::move_file`]) on a click, waits
//! for the file's own save before moving, and offers Undo after a move.
//!
//! State is in a thread-local so an app's header and its file code reach it without being wired
//! together. Nothing here fetches by itself: it queues [`Net`] requests; [`calls`] turns one into
//! the HTTP calls to make and [`replies`] turns their answers into [`Reply`]s for [`apply`]. The web
//! apps send them with [`pump`] (same-origin fetch), the desktop programs with [`pump_with`] and
//! their connected server, tests with fake answers.
//!
//! A file on this computer (desktop, not on a server) gets the hover only ([`sync_local`]):
//! "This computer › Documents", no Move.

use std::cell::RefCell;
use std::collections::HashMap;

use egui::{Color32, Rect};
use serde_json::Value as Json;

use super::Look;
use super::folder_browse::Place as Top;
use super::move_file::{MoveEvent, MoveFlow, MoveFolder};
use crate::saved::{FOREIGN, said_yes};

/// Where the file is, as the server words it to this person.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaceInfo {
    pub crumbs: Vec<(String, Option<String>)>,
    pub text: String,
    pub can_move: bool,
    pub owner: String,
}

/// A request for the app to send.
#[derive(Clone, Debug, PartialEq)]
pub enum Net {
    Place(String),
    /// The people list and the folder list (two calls).
    List,
    /// `from`: the file's own path (folder/name), which the server checks it is still at.
    Move {
        id: String,
        to: String,
        from: String,
    },
    Undo {
        id: String,
        to: String,
        from: String,
        name: String,
    },
    NewFolder(String),
}

/// A move the server made: the file's new name, folder and (when it said) version.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moved {
    pub name: String,
    pub folder: String,
    pub version: Option<String>,
}

/// What came back.
#[derive(Clone, Debug)]
pub enum Reply {
    Place(Result<PlaceInfo, String>),
    /// The folder listing (`GET api/files`), or why it couldn't be read.
    List(Result<Json, String>),
    Moved(Result<Moved, String>),
    Undone(Result<(), String>),
    FolderMade(Result<String, String>),
    /// The people list: username -> display name.
    Users(HashMap<String, String>),
}

/// The app's own pieces the dialog and the toast are drawn with.
pub struct Host<'a> {
    pub look: &'a Look,
    pub icon: &'a dyn Fn(&str, Color32) -> Option<egui::Image<'static>>,
    /// Names a control for the test hook (`house::target`).
    pub target: &'a dyn Fn(&egui::Context, &str, Rect),
    /// A dialog is open this frame (the app keeps its keys away from the editor).
    pub modal: &'a dyn Fn(&egui::Context),
    /// Shows a toast (text, action).
    pub say: &'a dyn Fn(&egui::Context, &str, Option<&str>),
    /// Draws the toast; true when its action was clicked this frame.
    pub show: &'a dyn Fn(&egui::Context) -> bool,
}

impl Host<'_> {
    /// The toast through the shared message bar (Docs and Slides; Sheets has its own snackbar
    /// that also records what showed for its test hook).
    pub fn bar_say(ctx: &egui::Context, text: &str, action: Option<&str>) {
        super::message_bar::say(ctx, OWNER, text, action);
    }

    /// Draws the shared message bar and names its parts (`snackbar`, `snackbar:action`).
    pub fn bar_show(ctx: &egui::Context, look: &Look, target: &dyn Fn(&egui::Context, &str, Rect)) -> bool {
        let out = super::message_bar::show(ctx, look);
        if let Some(r) = out.bar {
            target(ctx, "snackbar", r);
        }
        if let Some(r) = out.action {
            target(ctx, "snackbar:action", r);
        }
        super::message_bar::take_action(ctx, OWNER)
    }
}

/// Docs' and Slides' way of drawing it: the toast on the shared message bar, nothing else to
/// hold (their dialogs keep the keys themselves).
pub fn ui_with_bar(
    ctx: &egui::Context,
    saved: bool,
    look: &Look,
    icon: &dyn Fn(&str, Color32) -> Option<egui::Image<'static>>,
    target: &dyn Fn(&egui::Context, &str, Rect),
) {
    let show = |ctx: &egui::Context| Host::bar_show(ctx, look, target);
    let host = Host { look, icon, target, modal: &|_| {}, say: &Host::bar_say, show: &show };
    ui(ctx, saved, &host);
}

/// The message bar owner of the shared toast.
const OWNER: &str = "place_move";

struct Undo {
    id: String,
    now: String,
    was: String,
    name: String,
    /// The toast it belongs to ("Moved to Home"): gone from the bar = Undo is gone too.
    said: String,
}

/// A move answered without the file's new name (a move to another disk): the toast and Undo wait
/// for the folder list to say it.
struct Naming {
    label: String,
    was: String,
    old_name: String,
}

#[derive(Default)]
struct St {
    /// Prefix of the dialog's click targets: `sheets:move`, `docs:move`, `slides:move`.
    prefix: String,
    me: String,
    id: String,
    name: String,
    folder: String,
    place: Option<PlaceInfo>,
    /// A file on this computer: hover only, nothing to ask the server.
    local: bool,
    flow: Option<MoveFlow>,
    /// A click is waiting for the folder list.
    opening: bool,
    rows: Vec<MoveFolder>,
    /// Why the last folder list failed ("Couldn't load folders" in the dialog).
    list_err: Option<String>,
    tops: Vec<(String, String)>,
    /// The server has accounts (sign-in on): only then is "Change who owns it?" asked.
    accounts: bool,
    /// The move sent and not answered yet (name, folder before).
    sent: Option<(String, String)>,
    naming: Option<Naming>,
    undo: Option<Undo>,
    /// The file an Undo was sent for (its answer is ignored once another file is open).
    undoing: Option<Undo>,
    /// A move done, for the app's own file code (its folder for "keep a copy", its version).
    moved: Option<Moved>,
    names: HashMap<String, String>,
    say: Option<String>,
    queue: Vec<Net>,
    error: Option<String>,
    /// Card 340 S2d: a `.doc`/`.rtf` before its first Save ([`sync_first_save`]): Move only picks
    /// where that save goes; nothing is sent to the server.
    first_save: bool,
    /// A folder was picked for the first save: the original's place reply no longer draws it.
    picked: bool,
    /// The person may make that first save (someone who may only view can't, so picks nothing).
    may_pick: bool,
}

thread_local! {
    static ST: RefCell<St> = RefCell::new(St { ..St::default() });
}

fn with<R>(f: impl FnOnce(&mut St) -> R) -> R {
    ST.with(|s| f(&mut s.borrow_mut()))
}

fn fresh(prefix: &str, me: &str) -> St {
    St { prefix: prefix.to_string(), me: me.to_string(), ..St::default() }
}

/// Forgets everything (tests).
pub fn reset() {
    with(|s| *s = fresh("", ""));
}

/// The open file, from the app each frame: `app` names the targets (`docs` → `docs:move:…`), `me`
/// is the signed-in username ("" when none), `file` is (id, name, folder) or None when it isn't on
/// the server. A new id or a changed folder (our move, or another tab's) reads the place again.
pub fn sync(app: &str, me: &str, file: Option<(&str, &str, &str)>) {
    let prefix = format!("{app}:move");
    with(|s| {
        s.prefix = prefix;
        s.me = me.to_string();
        match file {
            None => {
                if !s.id.is_empty() {
                    *s = fresh(&s.prefix, me);
                }
            }
            Some((id, name, folder)) => {
                // A file's own state never carries over from a first-save one (card 340 S2d).
                if s.id != id || s.local || s.first_save {
                    *s = fresh(&s.prefix, me);
                    s.id = id.to_string();
                }
                s.name = name.to_string();
                if s.folder != folder || s.place.is_none() && !s.queue.contains(&Net::Place(id.to_string())) && s.error.is_none() {
                    s.folder = folder.to_string();
                    s.queue.retain(|n| !matches!(n, Net::Place(_)));
                    s.queue.push(Net::Place(id.to_string()));
                }
            }
        }
    });
}

/// Card 340 S2d: a `.doc`/`.rtf` open in Docs before its first Save, which makes a new `.docx`.
/// `file` = (the original's id, the name that save makes, the folder it goes to). The icon reads
/// the original's place; Move never moves the original: it only picks the folder the first save
/// goes to, handed to the app by [`take_moved`] (no server call, no Undo). The save's new id
/// (a plain [`sync`]) ends this. `may_pick` false: the person may only view, so there is no first
/// save and the icon only says where the original is.
pub fn sync_first_save(app: &str, me: &str, file: (&str, &str, &str), may_pick: bool) {
    let (id, name, folder) = file;
    with(|s| {
        if !s.first_save || s.id != id {
            *s = fresh(&format!("{app}:move"), me);
            s.id = id.to_string();
            s.first_save = true;
            s.folder = folder.to_string();
            s.queue.push(Net::Place(id.to_string()));
        }
        s.me = me.to_string();
        s.name = name.to_string();
        s.folder = folder.to_string();
        s.may_pick = may_pick;
        if let Some(p) = &mut s.place {
            p.can_move = may_pick;
        }
        if !may_pick {
            s.flow = None;
            s.opening = false;
        }
    });
}

/// The first save's folder picked in the Move dialog (card 340 S2d): drawn and handed to the app.
fn pick_first_save(s: &mut St, to: String) {
    let label = label_of(s, &to);
    s.folder = to.clone();
    s.picked = true;
    s.place = Some(PlaceInfo { crumbs: vec![(label.clone(), Some(to.clone()))], text: label.clone(), can_move: true, owner: String::new() });
    s.moved = Some(Moved { name: s.name.clone(), folder: to, version: None });
    s.say = Some(format!("Its first save goes to {label}; the original stays where it is"));
}

/// A file on this computer (desktop program): the hover names its folder, "This computer ›
/// Documents"; there is no Move (James 7 Dec: such a click opens the computer's own folder window).
pub fn sync_local(path: Option<&std::path::Path>) {
    with(|s| {
        let Some(path) = path else {
            if s.local {
                *s = fresh(&s.prefix, &s.me);
            }
            return;
        };
        let dir = path.parent().and_then(|d| d.file_name()).map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        let text = if dir.is_empty() { "This computer".to_string() } else { format!("This computer \u{203a} {dir}") };
        if s.local && s.place.as_ref().is_some_and(|p| p.text == text) {
            return;
        }
        *s = fresh(&s.prefix, &s.me);
        s.local = true;
        s.place = Some(PlaceInfo {
            crumbs: text.split(" \u{203a} ").map(|c| (c.to_string(), None)).collect(),
            text,
            can_move: false,
            owner: String::new(),
        });
    });
}

/// The place to draw, once known.
pub fn place() -> Option<PlaceInfo> {
    with(|s| s.place.clone())
}

/// The folder icon was clicked: a person who can change the file gets the Move dialog (after the
/// folder list arrives). A viewer, or a file on this computer, gets nothing to move.
pub fn click() {
    with(|s| {
        if !s.local && s.place.as_ref().is_some_and(|p| p.can_move) && s.flow.is_none() {
            s.opening = true;
            s.queue.push(Net::List);
        }
    });
}

/// The requests waiting to be sent.
pub fn take_requests() -> Vec<Net> {
    with(|s| std::mem::take(&mut s.queue))
}

/// A move the server made since the last call, for the app's file code: its folder (where a
/// "keep a copy" goes) and its version (the next save's If-Match), so the next save is a plain
/// save of the same file.
pub fn take_moved() -> Option<Moved> {
    with(|s| s.moved.take())
}

fn open_flow(s: &mut St) {
    let tops: Vec<Top> = s.tops.iter().map(|(id, label)| Top { id: id.clone(), label: label.clone() }).collect();
    let title = s.name.rsplit_once('.').map_or(s.name.as_str(), |(t, _)| t);
    let mut flow = MoveFlow::new(&format!("\u{201c}{title}\u{201d}"), true, &s.prefix, tops, &s.folder);
    flow.person = super::move_file::person_namer(s.me.clone(), s.names.clone());
    // Sign-in off: nobody owns anything, so there is no owner to ask about (S4 review).
    flow.owners = if s.accounts { s.place.iter().map(|p| p.owner.clone()).filter(|o| !o.is_empty()).collect() } else { Vec::new() };
    answer(s, &mut flow);
    s.flow = Some(flow);
}

fn answer(s: &St, flow: &mut MoveFlow) {
    let here = s.folder.clone();
    match &s.list_err {
        None => flow.answer(Ok(&s.rows), |_| true, |full| full == here),
        Some(e) => flow.answer(Err(e), |_| true, |full| full == here),
    }
}

fn label_of(s: &St, folder: &str) -> String {
    s.tops.iter().find(|(id, _)| id == folder).map(|(_, l)| l.clone()).unwrap_or_else(|| folder.rsplit('/').next().unwrap_or("").to_string())
}

/// "Moved to …" with its Undo, once the file's new name is known.
fn moved_to(s: &mut St, label: String, was: String, old_name: String) {
    let said = format!("Moved to {label}");
    s.undo = Some(Undo { id: s.id.clone(), now: path_of(&s.folder, &s.name), was, name: old_name, said: said.clone() });
    s.say = Some(said);
}

/// Takes a reply (the app's, or a test's).
pub fn apply(ctx: &egui::Context, r: Reply) {
    with(|s| match r {
        Reply::Place(Ok(p)) => {
            if s.local {
                return;
            }
            s.error = None;
            if s.first_save {
                // The new file is the person's to place, whatever they may do to the original
                // (unless they may only view: then no first save comes);
                // once a folder is picked, that folder is what the icon shows.
                if !s.picked {
                    s.place = Some(PlaceInfo { can_move: s.may_pick, owner: String::new(), ..p });
                }
                return;
            }
            s.place = Some(p);
        }
        Reply::Place(Err(e)) => s.error = Some(e),
        Reply::Users(n) => s.names = n,
        Reply::List(v) => {
            match v {
                Ok(v) => {
                    let (rows, tops) = move_source(&v);
                    s.accounts = v.get("space").is_some();
                    s.rows = rows;
                    s.list_err = None;
                    s.tops = tops;
                    // A move that came back without the new name: the listing says it.
                    if let Some(n) = s.naming.take() {
                        let found = v["files"].as_array().into_iter().flatten().find(|f| f["id"].as_str() == Some(s.id.as_str()));
                        match found.and_then(|f| f["name"].as_str()) {
                            Some(name) if !name.is_empty() => {
                                s.name = name.to_string();
                                moved_to(s, n.label, n.was, n.old_name);
                            }
                            // Unknown name: an Undo would name the wrong path (409), so none.
                            _ => s.say = Some(format!("Moved to {}", n.label)),
                        }
                    }
                }
                Err(e) => {
                    s.list_err = Some(e);
                    if let Some(n) = s.naming.take() {
                        s.say = Some(format!("Moved to {}", n.label));
                    }
                }
            }
            if s.opening {
                s.opening = false;
                open_flow(s);
            } else if let Some(mut flow) = s.flow.take() {
                answer(s, &mut flow);
                s.flow = Some(flow);
            }
        }
        Reply::Moved(Ok(m)) => {
            // A reply for a move this tab no longer waits for (another file opened since): ignored,
            // so its Undo can never name the wrong file.
            let Some((old_name, was)) = s.sent.take() else { return };
            let label = label_of(s, &m.folder);
            s.folder = m.folder.clone();
            s.queue.push(Net::Place(s.id.clone()));
            if m.name.is_empty() {
                // Moved to another disk: the answer has no name. Ask the listing before saying
                // "Moved to" or offering an Undo that would 409 (S4 review).
                s.naming = Some(Naming { label, was, old_name });
                s.queue.push(Net::List);
            } else {
                s.name = m.name.clone();
                moved_to(s, label, was, old_name);
            }
            s.moved = Some(Moved { name: s.name.clone(), ..m });
        }
        Reply::Moved(Err(e)) => {
            if s.sent.take().is_none() {
                return;
            }
            s.say = Some(format!("Couldn't move it: {e}"));
        }
        Reply::Undone(r) => {
            // An answer for a file no longer open says nothing here (S4 review).
            let Some(u) = s.undoing.take().filter(|u| u.id == s.id) else { return };
            let said = match &r {
                Ok(()) => "Moved back".to_string(),
                Err(e) => format!("Couldn't undo: {e}"),
            };
            if r.is_err_and(|e| e == FOREIGN) {
                // A page before the server answered: the file is still where it was moved to, and Undo stays.
                let (folder, name) = u.now.rsplit_once('/').unwrap_or(("", &u.now));
                (s.folder, s.name) = (folder.to_string(), name.to_string());
                s.moved = Some(Moved { name: s.name.clone(), folder: s.folder.clone(), version: None });
                s.undo = Some(Undo { said: said.clone(), ..u });
            }
            s.say = Some(said);
            s.queue.push(Net::Place(s.id.clone()));
        }
        Reply::FolderMade(Ok(path)) => {
            if let Some(flow) = s.flow.as_mut() {
                flow.select_when_listed(path);
            }
            s.queue.push(Net::List);
        }
        Reply::FolderMade(Err(e)) => s.say = Some(format!("Couldn't make the folder: {e}")),
    });
    ctx.request_repaint();
}

/// Draws the dialog and the Undo bar, and does what they ask. `saved`: the file's own edits are
/// all on the server (the chip reads Saved), so a move can't leave them behind.
pub fn ui(ctx: &egui::Context, saved: bool, host: &Host<'_>) {
    #[cfg(target_arch = "wasm32")]
    pump(ctx);
    let flow = with(|s| s.flow.take());
    if let Some(mut flow) = flow {
        flow.saving = !saved;
        (host.modal)(ctx);
        let (asked, targets) = flow.ui(ctx, host.look, true, host.icon);
        for (n, r) in targets {
            (host.target)(ctx, &n, r);
        }
        with(|s| {
            match asked {
                Some(MoveEvent::Browse) => {
                    answer(s, &mut flow);
                    ctx.request_repaint();
                }
                Some(MoveEvent::NewFolder { parent }) => {
                    s.queue.push(Net::NewFolder(parent));
                    ctx.request_repaint();
                }
                // The shared flow has already asked "Change who owns it?" when the owner changes
                // (card 310 data review): Use comes only after the person said Move.
                Some(MoveEvent::Use { to, .. }) => {
                    if s.first_save {
                        pick_first_save(s, to);
                        ctx.request_repaint();
                        return;
                    }
                    s.sent = Some((s.name.clone(), s.folder.clone()));
                    // The server's `from` check wants the file's path, not its folder.
                    s.queue.push(Net::Move { id: s.id.clone(), to, from: path_of(&s.folder, &s.name) });
                    // Sent by the next frame's pump: ask for that frame.
                    ctx.request_repaint();
                    return;
                }
                Some(MoveEvent::Cancel) => return,
                None => {}
            }
            s.flow = Some(flow);
        });
    }
    if let Some(text) = with(|s| s.say.take()) {
        let undo = with(|s| s.undo.as_ref().is_some_and(|u| u.said == text)).then_some("Undo");
        (host.say)(ctx, &text, undo);
    }
    // Read what is showing BEFORE drawing: a click on the action takes the message down.
    let showing = super::message_bar::current(ctx).map(|m| m.text);
    let clicked = (host.show)(ctx);
    with(|s| {
        // Undo is used once, and only while our own "Moved to …" shows (another message's action
        // on the shared bar never undoes a move).
        let ours = s.undo.as_ref().is_some_and(|u| showing.as_deref() == Some(u.said.as_str()));
        match s.undo.take() {
            Some(u) if ours && clicked => {
                // Back where it was: the next move's `from` and the app's copy folder follow.
                s.folder = u.was.clone();
                s.name = u.name.clone();
                s.moved = Some(Moved { name: u.name.clone(), folder: u.was.clone(), version: None });
                s.queue.push(Net::Undo { id: u.id.clone(), to: u.was.clone(), from: u.now.clone(), name: u.name.clone() });
                s.undoing = Some(u);
                ctx.request_repaint();
            }
            Some(u) if ours => s.undo = Some(u),
            _ => {}
        }
    });
}

/// A file's path from its folder and name, as the server's `?from=` check reads it.
fn path_of(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") }
}

/// For the test hook: what the icon and the dialog show now.
pub fn test_state() -> Json {
    with(|s| {
        serde_json::json!({
            "id": s.id, "folder": s.folder, "local": s.local, "first_save": s.first_save, "picked": s.picked,
            "place": s.place.as_ref().map(|p| p.text.clone()),
            "can_move": s.place.as_ref().map(|p| p.can_move),
            "open": s.flow.is_some(),
            "saving": s.flow.as_ref().map(|f| f.saving),
            "now_in": s.flow.as_ref().map(|f| f.now_in.clone()),
            "undo": s.undo.is_some(),
            // "Change who owns it?" while the flow asks it (targets <app>:move:owner:cancel/move).
            "owner_ask": s.flow.as_ref().and_then(|f| f.owner_asked()),
            "waiting": s.queue.len(),
        })
    })
}

/// Parses the place route's reply.
pub fn parse_place(v: &Json) -> PlaceInfo {
    PlaceInfo {
        crumbs: v["crumbs"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| (c["label"].as_str().unwrap_or("").to_string(), c["folder"].as_str().map(str::to_string)))
            .collect(),
        text: v["text"].as_str().unwrap_or("").to_string(),
        can_move: v["can_move"].as_bool().unwrap_or(false),
        owner: v["owner"].as_str().unwrap_or("").to_string(),
    }
}

/// The Move picker's folder rows and top places from a `GET api/files` reply, for an editor,
/// which has no Drive screen to ask (same rules as Drive's own Move to…).
pub fn move_source(v: &Json) -> (Vec<MoveFolder>, Vec<(String, String)>) {
    let s = |x: &Json, k: &str| x[k].as_str().unwrap_or("").to_string();
    let info = v["folder_info"].as_object().cloned().unwrap_or_default();
    let folders: Vec<MoveFolder> = v["folders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f.as_str())
        .map(|p| {
            let i = info.get(p).cloned().unwrap_or_default();
            MoveFolder {
                path: p.into(),
                owner: s(&i, "owner"),
                role: i["role"].as_str().unwrap_or("owner").into(),
                shared: i["shared"].as_bool().unwrap_or(false),
            }
        })
        .collect();
    let under = |path: &str, top: &str| path.strip_prefix(top).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    let name_of = |p: &str| p.rsplit('/').next().unwrap_or(p).to_string();
    let accounts = v.get("space").is_some();
    let space = s(v, "space");
    let mine = match v.get("my_files_library") {
        Some(p) => p.as_str().map(str::to_string),
        None => Some(space.clone()),
    };
    let name_of_user = |u: &str| {
        v["people"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|p| p["username"].as_str() == Some(u))
            .and_then(|p| p["name"].as_str())
            .unwrap_or(u)
            .to_string()
    };
    let owner_of = |path: &str| {
        folders
            .iter()
            .filter(|f| !f.owner.is_empty() && under(path, &f.path))
            .max_by_key(|f| f.path.len())
            .map_or_else(|| path.split('/').next().unwrap_or("").to_string(), |f| f.owner.clone())
    };
    let shared = v["shared"]["folders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str())
        .filter(|t| folders.iter().find(|f| f.path == *t).is_some_and(|f| crate::Role::from_you(Some(&f.role)).can_edit()))
        .map(|t| (t.to_string(), format!("{} (shared by {})", name_of(t), name_of_user(&owner_of(t)))))
        .collect::<Vec<_>>();
    let admin = v["admin"].as_bool().unwrap_or(!accounts);
    let everyone = folders
        .iter()
        .filter(|f| accounts && admin && !f.path.contains('/') && f.path != space && !f.path.is_empty())
        .map(|f| (f.path.clone(), format!("{}'s files", name_of_user(&f.path))))
        .collect::<Vec<_>>();
    let tops = super::move_file::places_from(mine.as_deref(), shared.into_iter(), everyone.into_iter());
    (folders, tops)
}

/// Percent-encodes a query value (as JavaScript's encodeURIComponent).
fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The HTTP calls (method, path under the app's base) one request needs, in order.
pub fn calls(n: &Net) -> Vec<(&'static str, String)> {
    match n {
        Net::Place(id) => vec![("GET", format!("/api/files/{}/place", enc(id)))],
        Net::List => vec![("GET", "/api/users".into()), ("GET", "/api/files".into())],
        Net::Move { id, to, from } => vec![("POST", format!("/api/files/{}/move?folder={}&from={}", enc(id), enc(to), enc(from)))],
        Net::Undo { id, to, from, name } => {
            vec![("POST", format!("/api/files/{}/move?folder={}&from={}&as={}", enc(id), enc(to), enc(from), enc(name)))]
        }
        Net::NewFolder(parent) => vec![("POST", format!("/api/folders?path={}&name=New%20folder", enc(parent)))],
    }
}

/// One call's answer: (status, body), or why it couldn't be sent.
pub type Answer = Result<(u16, Vec<u8>), String>;

/// The replies to apply from the answers to [`calls`]`(&n)` (same order).
pub fn replies(n: Net, answers: Vec<Answer>) -> Vec<Reply> {
    let json = |b: &[u8]| serde_json::from_slice::<Json>(b).unwrap_or_default();
    let fail = |s: u16, b: &[u8]| json(b)["error"].as_str().map_or(format!("server said {s}"), str::to_string);
    let changes = !matches!(n, Net::Place(_) | Net::List);
    let one = |a: Option<&Answer>| -> Result<Json, String> {
        match a {
            Some(Ok((s, b))) if *s < 400 && !(changes && !said_yes(*s, b)) => Ok(json(b)),
            Some(Ok((s, _))) if *s < 400 => Err(FOREIGN.into()),
            Some(Ok((s, b))) => Err(fail(*s, b)),
            Some(Err(e)) => Err(e.clone()),
            None => Err("no answer".into()),
        }
    };
    match n {
        Net::Place(_) => vec![Reply::Place(one(answers.first()).map(|v| parse_place(&v)))],
        Net::List => {
            let mut out = Vec::new();
            if let Ok(v) = one(answers.first()) {
                let names = v
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|p| Some((p["username"].as_str()?.to_string(), p["name"].as_str()?.to_string())))
                    .collect();
                out.push(Reply::Users(names));
            }
            // A failed listing is said so ("Couldn't load folders"), never shown as no folders.
            out.push(Reply::List(one(answers.get(1)).map_err(|e| e.to_string())));
            out
        }
        Net::Move { to, .. } => vec![Reply::Moved(one(answers.first()).map(|v| Moved {
            name: v["name"].as_str().unwrap_or("").to_string(),
            folder: to,
            version: v["version"].as_str().map(str::to_string),
        }))],
        Net::Undo { .. } => vec![Reply::Undone(one(answers.first()).map(|_| ()))],
        Net::NewFolder(_) => vec![Reply::FolderMade(one(answers.first()).map(|v| v["path"].as_str().unwrap_or("").to_string()))],
    }
}

/// Sends the waiting requests one by one with `call` (a desktop program's connected server) and
/// applies the answers.
pub fn pump_with(ctx: &egui::Context, call: &dyn Fn(&str, &str) -> Answer) {
    for n in take_requests() {
        let answers = calls(&n).iter().map(|(m, p)| call(m, p)).collect();
        for r in replies(n, answers) {
            apply(ctx, r);
        }
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static INBOX: std::rc::Rc<RefCell<Vec<Reply>>> = Default::default();
}

/// Sends the queued requests and applies the replies that came back (web apps; paths are under
/// the page's own base, as every app's own calls are).
#[cfg(target_arch = "wasm32")]
pub fn pump(ctx: &egui::Context) {
    for r in INBOX.with(|i| std::mem::take(&mut *i.borrow_mut())) {
        apply(ctx, r);
    }
    for n in take_requests() {
        let inbox = INBOX.with(|i| i.clone());
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let mut answers = Vec::new();
            for (m, p) in calls(&n) {
                answers.push(web::fetch(m, &p).await);
            }
            inbox.borrow_mut().extend(replies(n, answers));
            ctx.request_repaint();
        });
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::JsCast as _;

    pub async fn fetch(method: &str, url: &str) -> super::Answer {
        let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
        let w = web_sys::window().ok_or("no window")?;
        let init = web_sys::RequestInit::new();
        init.set_method(method);
        init.set_credentials(web_sys::RequestCredentials::SameOrigin);
        let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(js)?;
        let resp: web_sys::Response = wasm_bindgen_futures::JsFuture::from(w.fetch_with_request(&req))
            .await
            .map_err(|_| "the file server can't be reached".to_string())?
            .dyn_into()
            .map_err(js)?;
        let buf = wasm_bindgen_futures::JsFuture::from(resp.array_buffer().map_err(js)?).await.map_err(js)?;
        Ok((resp.status(), js_sys::Uint8Array::new(&buf).to_vec()))
    }
}

#[cfg(test)]
#[path = "place_move_tests.rs"]
mod tests;
