//! Card 310 slice 4: the folder icon beside Sheets' title. Holds where the open file is (the
//! reply of `GET api/files/<id>/place`), opens the shared Move flow (design `ui::move_file`) on a
//! click, waits for the file's own save before moving, and offers Undo after a move.
//!
//! State is in a thread-local so the header (shell.rs) and the file code (files.rs) reach it
//! without being wired together. Nothing here fetches directly: it queues [`Net`] requests,
//! which `pump` sends in the web app; replies come back through [`apply`] (tests call it with
//! fake ones). The place is read again whenever the file's folder changes (own move, or another
//! tab's `Moved` through live.rs, which files.rs hands over in [`sync`]).

use std::cell::RefCell;

#[cfg(any(test, target_arch = "wasm32"))]
use serde_json::Value as Json;
#[cfg(any(test, target_arch = "wasm32"))]
use starbase_design::ui::folder_browse::Place as Top;
use starbase_design::ui::move_file::{MoveEvent, MoveFlow, MoveFolder};

use crate::{house, theme};

/// Prefix of the Move dialog's click targets: `sheets:move:main`, `…:row:<name>`, …
#[cfg(any(test, target_arch = "wasm32"))]
const PREFIX: &str = "sheets:move";

/// Where the file is, as the server words it to this person.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaceInfo {
    pub crumbs: Vec<(String, Option<String>)>,
    pub text: String,
    pub can_move: bool,
    pub owner: String,
}

/// A request for the web app to send.
#[derive(Clone, Debug, PartialEq)]
pub enum Net {
    #[cfg(any(test, target_arch = "wasm32"))]
    Place(String),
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

/// What came back.
#[cfg(any(test, target_arch = "wasm32"))]
#[derive(Clone, Debug)]
pub enum Reply {
    Place(Result<PlaceInfo, String>),
    List(Json),
    /// The move went through: the file's new (name, folder), or why not.
    Moved(Result<(String, String), String>),
    Undone(Result<(), String>),
    FolderMade(Result<String, String>),
    /// The people list: username -> display name.
    Users(std::collections::HashMap<String, String>),
}

struct Undo {
    id: String,
    now: String,
    was: String,
    name: String,
    /// The toast it belongs to ("Moved to Home"): gone from the bar = Undo is gone too.
    said: String,
}

#[derive(Default)]
struct St {
    id: String,
    name: String,
    folder: String,
    place: Option<PlaceInfo>,
    flow: Option<MoveFlow>,
    /// A click is waiting for the folder list.
    opening: bool,
    rows: Vec<MoveFolder>,
    #[cfg(any(test, target_arch = "wasm32"))]
    tops: Vec<(String, String)>,
    /// The move sent and not answered yet (name, folder before).
    sent: Option<(String, String)>,
    undo: Option<Undo>,
    /// username -> display name (the owner question names people by it).
    #[cfg(any(test, target_arch = "wasm32"))]
    names: std::collections::HashMap<String, String>,
    say: Option<String>,
    queue: Vec<Net>,
    #[cfg(any(test, target_arch = "wasm32"))]
    error: Option<String>,
}

thread_local! {
    static ST: RefCell<St> = RefCell::new(St::default());
}

fn with<R>(f: impl FnOnce(&mut St) -> R) -> R {
    ST.with(|s| f(&mut s.borrow_mut()))
}

/// Forgets everything (tests).
#[cfg(test)]
pub fn reset() {
    with(|s| *s = St::default());
}

/// The open file, from files.rs each frame: (id, name, folder), or None when it isn't on the
/// server. A new id or a changed folder (our move, or another tab's) reads the place again.
#[cfg(any(test, target_arch = "wasm32"))]
pub fn sync(file: Option<(&str, &str, &str)>) {
    with(|s| match file {
        None => {
            if !s.id.is_empty() {
                *s = St::default();
            }
        }
        Some((id, name, folder)) => {
            if s.id != id {
                *s = St::default();
                s.id = id.to_string();
            }
            s.name = name.to_string();
            if s.folder != folder || s.place.is_none() && !s.queue.contains(&Net::Place(id.to_string())) && s.error.is_none() {
                s.folder = folder.to_string();
                s.queue.retain(|n| !matches!(n, Net::Place(_)));
                s.queue.push(Net::Place(id.to_string()));
            }
        }
    });
}

/// The place to draw, once the server has said.
pub fn place() -> Option<PlaceInfo> {
    with(|s| s.place.clone())
}

/// The folder icon was clicked: a person who can change the file gets the Move dialog (after the
/// folder list arrives).
pub fn click() {
    with(|s| {
        if s.place.as_ref().is_some_and(|p| p.can_move) && s.flow.is_none() {
            s.opening = true;
            s.queue.push(Net::List);
        }
    });
}

/// The requests waiting to be sent.
#[cfg(any(test, target_arch = "wasm32"))]
pub fn take_requests() -> Vec<Net> {
    with(|s| std::mem::take(&mut s.queue))
}

/// My username (the owner question calls my own folders "me"). Tests have no account.
#[cfg(target_arch = "wasm32")]
fn my_username() -> String {
    crate::account::me().map(|m| m.username).unwrap_or_default()
}
#[cfg(all(test, not(target_arch = "wasm32")))]
fn my_username() -> String {
    String::new()
}

#[cfg(any(test, target_arch = "wasm32"))]
fn open_flow(s: &mut St) {
    let tops: Vec<Top> = s.tops.iter().map(|(id, label)| Top { id: id.clone(), label: label.clone() }).collect();
    let title = s.name.rsplit_once('.').map_or(s.name.as_str(), |(t, _)| t);
    let mut flow = MoveFlow::new(&format!("\u{201c}{title}\u{201d}"), true, PREFIX, tops, &s.folder);
    flow.person = starbase_design::ui::move_file::person_namer(my_username(), s.names.clone());
    flow.owners = s.place.iter().map(|p| p.owner.clone()).filter(|o| !o.is_empty()).collect();
    answer(s, &mut flow);
    s.flow = Some(flow);
}

fn answer(s: &St, flow: &mut MoveFlow) {
    let here = s.folder.clone();
    flow.answer(Ok(&s.rows), |_| true, |full| full == here);
}

/// Takes a reply (the web app's, or a test's).
#[cfg(any(test, target_arch = "wasm32"))]
pub fn apply(ctx: &egui::Context, r: Reply) {
    with(|s| match r {
        Reply::Place(Ok(p)) => {
            s.error = None;
            s.place = Some(p);
        }
        Reply::Place(Err(e)) => s.error = Some(e),
        Reply::Users(n) => s.names = n,
        Reply::List(v) => {
            let (rows, tops) = crate::home::move_source(&v);
            s.rows = rows;
            s.tops = tops;
            if s.opening {
                s.opening = false;
                open_flow(s);
            } else if let Some(mut flow) = s.flow.take() {
                answer(s, &mut flow);
                s.flow = Some(flow);
            }
        }
        Reply::Moved(Ok((name, folder))) => {
            // A reply for a move this tab no longer waits for (another file opened since): ignored,
            // so its Undo can never name the wrong file.
            let Some((old_name, was)) = s.sent.take() else { return };
            let label = s
                .tops
                .iter()
                .find(|(id, _)| *id == folder)
                .map(|(_, l)| l.clone())
                .unwrap_or_else(|| folder.rsplit('/').next().unwrap_or("").to_string());
            let said = format!("Moved to {label}");
            s.undo = Some(Undo { id: s.id.clone(), now: path_of(&folder, &name), was, name: old_name, said: said.clone() });
            s.say = Some(said);
            s.name = name;
            s.folder = folder;
            s.queue.push(Net::Place(s.id.clone()));
        }
        Reply::Moved(Err(e)) => {
            if s.sent.take().is_none() {
                return;
            }
            s.say = Some(format!("Couldn't move it: {e}"));
        }
        Reply::Undone(r) => {
            s.undo = None;
            s.say = Some(match r {
                Ok(()) => "Moved back".to_string(),
                Err(e) => format!("Couldn't undo: {e}"),
            });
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
pub fn ui(ctx: &egui::Context, saved: bool) {
    #[cfg(target_arch = "wasm32")]
    pump(ctx);
    let flow = with(|s| s.flow.take());
    if let Some(mut flow) = flow {
        flow.saving = !saved;
        crate::input::note_modal(ctx);
        let (asked, targets) = flow.ui(ctx, theme::look(), true, &|n, c| crate::icons::icon_in(n, c));
        for (n, r) in targets {
            house::target(ctx, &n, r);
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
                    s.sent = Some((s.name.clone(), s.folder.clone()));
                    // The server's `from` check wants the file's path, not its folder: a folder
                    // there made every move fail with 409 (found by the browser run).
                    s.queue.push(Net::Move { id: s.id.clone(), to, from: path_of(&s.folder, &s.name) });
                    // Sent by the next frame's pump: ask for that frame, or the web app sits
                    // idle until the mouse moves again.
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
        let undo = with(|s| s.undo.is_some()).then_some("Undo").filter(|_| text.starts_with("Moved to"));
        crate::house::snackbar(ctx, &text, undo);
    }
    // Read what is showing BEFORE drawing: a click on the action takes the message down.
    let showing = starbase_design::ui::message_bar::current(ctx).map(|m| m.text);
    let clicked = crate::house::show_snackbar(ctx);
    with(|s| {
        // Undo is used once, and only while our own "Moved to …" shows (another message's action
        // on the shared bar never undoes a move).
        let ours = s.undo.as_ref().is_some_and(|u| showing.as_deref() == Some(u.said.as_str()));
        match s.undo.take() {
            Some(u) if ours && clicked => {
                s.queue.push(Net::Undo { id: u.id, to: u.was, from: u.now, name: u.name });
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
#[cfg(any(test, target_arch = "wasm32"))]
pub fn test_state() -> Json {
    with(|s| {
        serde_json::json!({
            "id": s.id, "folder": s.folder,
            "place": s.place.as_ref().map(|p| p.text.clone()),
            "can_move": s.place.as_ref().map(|p| p.can_move),
            "open": s.flow.is_some(),
            "saving": s.flow.as_ref().map(|f| f.saving),
            "now_in": s.flow.as_ref().map(|f| f.now_in.clone()),
            "undo": s.undo.is_some(),
            // "Change who owns it?" while the flow asks it (targets sheets:move:owner:cancel/move).
            "owner_ask": s.flow.as_ref().and_then(|f| f.owner_asked()),
            "waiting": s.queue.len(),
        })
    })
}

/// Parses the place route's reply.
#[cfg(any(test, target_arch = "wasm32"))]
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

#[cfg(target_arch = "wasm32")]
thread_local! {
    static INBOX: std::rc::Rc<RefCell<Vec<Reply>>> = Default::default();
}

/// Sends the queued requests and applies the replies that came back (web app).
#[cfg(target_arch = "wasm32")]
fn pump(ctx: &egui::Context) {
    use crate::files::{Method, enc, fetch};
    for r in INBOX.with(|i| std::mem::take(&mut *i.borrow_mut())) {
        apply(ctx, r);
    }
    for n in take_requests() {
        let inbox = INBOX.with(|i| i.clone());
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let json = |b: &[u8]| serde_json::from_slice::<Json>(b).unwrap_or_default();
            let fail = |s: u16, b: &[u8]| json(b)["error"].as_str().map_or(format!("server said {s}"), str::to_string);
            let reply = match n {
                Net::Place(id) => match fetch(Method::Get, &format!("api/files/{id}/place"), None, None).await {
                    Ok((s, _, b)) if s < 400 => Reply::Place(Ok(parse_place(&json(&b)))),
                    Ok((s, _, b)) => Reply::Place(Err(fail(s, &b))),
                    Err(e) => Reply::Place(Err(e)),
                },
                Net::List => {
                    if let Ok((st, _, b)) = fetch(Method::Get, "api/users", None, None).await
                        && st < 400
                    {
                        let names = json(&b)
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|p| Some((p["username"].as_str()?.to_string(), p["name"].as_str()?.to_string())))
                            .collect();
                        inbox.borrow_mut().push(Reply::Users(names));
                    }
                    let files = fetch(Method::Get, "api/files", None, None).await;
                    match files {
                        Ok((s, _, b)) if s < 400 => Reply::List(json(&b)),
                        _ => Reply::List(Json::Null),
                    }
                }
                Net::Move { id, to, from } => {
                    let url = format!("api/files/{id}/move?folder={}&from={}", enc(&to), enc(&from));
                    Reply::Moved(match fetch(Method::Post, &url, None, None).await {
                        Ok((s, _, b)) if s < 400 => Ok((json(&b)["name"].as_str().unwrap_or("").to_string(), to)),
                        Ok((s, _, b)) => Err(fail(s, &b)),
                        Err(e) => Err(e),
                    })
                }
                Net::Undo { id, to, from, name } => {
                    let url = format!("api/files/{id}/move?folder={}&from={}&as={}", enc(&to), enc(&from), enc(&name));
                    Reply::Undone(match fetch(Method::Post, &url, None, None).await {
                        Ok((s, _, _)) if s < 400 => Ok(()),
                        Ok((s, _, b)) => Err(fail(s, &b)),
                        Err(e) => Err(e),
                    })
                }
                Net::NewFolder(parent) => {
                    let url = format!("api/folders?path={}&name=New%20folder", enc(&parent));
                    Reply::FolderMade(match fetch(Method::Post, &url, None, None).await {
                        Ok((s, _, b)) if s < 400 => Ok(json(&b)["path"].as_str().unwrap_or("").to_string()),
                        Ok((s, _, b)) => Err(fail(s, &b)),
                        Err(e) => Err(e),
                    })
                }
            };
            inbox.borrow_mut().push(reply);
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::cell::Cell;
    use std::cell::Cell as Cell2;

    fn info(text: &str, can_move: bool) -> PlaceInfo {
        PlaceInfo { crumbs: text.split(" \u{203a} ").map(|c| (c.to_string(), None)).collect(), text: text.into(), can_move, owner: "ada".into() }
    }

    fn files() -> Json {
        serde_json::json!({
            "space": "ada",
            "files": [],
            "folders": ["ada", "ada/Work", "ada/Work/2026", "ada/Home"]
        })
    }

    /// The header's folder icon and the dialog, as the shell wires them (shell.rs title_and_menus).
    fn app(saved: bool) -> (Harness<'static, ()>, std::rc::Rc<Cell2<Vec<(String, egui::Rect)>>>, std::rc::Rc<Cell<bool>>) {
        let targets = std::rc::Rc::new(Cell2::new(Vec::new()));
        let saved_flag = std::rc::Rc::new(Cell::new(saved));
        let (t, f) = (targets.clone(), saved_flag.clone());
        let h = Harness::builder().with_size(egui::vec2(1000.0, 800.0)).allow_missing_glyphs().build_ui(move |ui| {
            let mut out = starbase_design::header::Out::default();
            if let Some(p) = place() {
                let pl = starbase_design::header::Place { crumbs: &p.crumbs, text: &p.text, can_move: p.can_move };
                starbase_design::header::place_button(ui, theme::look(), &pl, &mut out);
            }
            if out.place {
                click();
            }
            CTX.with(|c| c.set(Some(ui.ctx().clone())));
            super::ui(ui.ctx(), f.get());
            let mut all = out.targets.iter().map(|(n, r)| (n.to_string(), *r)).collect::<Vec<_>>();
            t.set(all);
        });
        (h, targets, saved_flag)
    }

    fn press(h: &mut Harness<'_, ()>, at: egui::Pos2) {
        h.event(egui::Event::PointerMoved(at));
        h.step();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            h.step();
        }
    }

    thread_local! { static CTX: Cell2<Option<egui::Context>> = const { Cell2::new(None) }; }

    fn target(t: &Cell2<Vec<(String, egui::Rect)>>, name: &str) -> egui::Rect {
        let v = t.take();
        let own = v.iter().find(|(n, _)| n == name).map(|(_, r)| *r);
        t.set(v);
        own.or_else(|| {
            CTX.with(|c| {
                c.take().and_then(|ctx| {
                    // What the browser script reads: the controls drawn in the latest passes.
                    let r = house::targets(&ctx).get(name).and_then(|v| {
                        Some(egui::Rect::from_center_size(egui::pos2(v[0].as_f64()? as f32, v[1].as_f64()? as f32), egui::vec2(2.0, 2.0)))
                    });
                    c.set(Some(ctx));
                    r
                })
            })
        })
        .unwrap_or_else(|| {
            CTX.with(|c| {
                let ctx = c.take().unwrap();
                let all = house::targets(&ctx);
                panic!("no target {name}; drawn: {:?}", all.as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()))
            })
        })
    }

    fn open_with_file(h: &mut Harness<'_, ()>) {
        reset();
        sync(Some(("f1", "Budget.xlsx", "ada/Work/2026")));
        assert_eq!(take_requests(), vec![Net::Place("f1".into())], "the place is asked for on open");
        apply(&h.ctx, Reply::Place(Ok(info("My files \u{203a} Work \u{203a} 2026", true))));
        h.run();
    }

    /// Done when 1: a click on `bar:place` opens "Move "Budget"".
    #[test]
    fn click_on_the_folder_icon_opens_move() {
        let (mut h, t, _) = app(true);
        open_with_file(&mut h);
        press(&mut h, target(&t, "bar:place").center());
        assert_eq!(take_requests(), vec![Net::List], "the click asks for the folders");
        apply(&h.ctx, Reply::List(files()));
        h.run();
        assert!(h.query_by_label("Move \u{201c}Budget\u{201d}").is_some(), "the picker opens");
        assert!(h.query_by_label("Move here").is_some(), "Move here is on when saved");
    }

    /// Done when 2: with unsaved edits Move reads "Saving first…" and moves nothing.
    #[test]
    fn unsaved_edits_make_move_wait() {
        let (mut h, t, _) = app(false);
        open_with_file(&mut h);
        press(&mut h, target(&t, "bar:place").center());
        take_requests();
        apply(&h.ctx, Reply::List(files()));
        h.run();
        assert!(h.query_by_label("Saving first\u{2026}").is_some(), "the button says why");
        let main = target(&t, "sheets:move:main");
        press(&mut h, main.center());
        assert!(take_requests().iter().all(|n| !matches!(n, Net::Move { .. })), "no move while saving");
    }

    /// Moving into a folder sends the move with `from=`, then shows "Moved to …" with Undo; Undo goes back.
    #[test]
    fn move_then_undo() {
        let (mut h, t, _) = app(true);
        open_with_file(&mut h);
        press(&mut h, target(&t, "bar:place").center());
        take_requests();
        apply(&h.ctx, Reply::List(files()));
        h.run();
        // Up from 2026's parent (Work) to My files, then into Home.
        press(&mut h, target(&t, "sheets:move:back").center());
        h.run();
        press(&mut h, target(&t, "sheets:move:row:Home").center());
        h.run();
        press(&mut h, target(&t, "sheets:move:main").center());
        assert_eq!(take_requests(), vec![Net::Move { id: "f1".into(), to: "ada/Home".into(), from: "ada/Work/2026/Budget.xlsx".into() }]);
        apply(&h.ctx, Reply::Moved(Ok(("Budget.xlsx".into(), "ada/Home".into()))));
        h.run();
        assert!(h.query_by_label("Moved to Home").is_some(), "the toast says where");
        assert_eq!(take_requests(), vec![Net::Place("f1".into())], "the place is read again");
        press(&mut h, target(&t, "snackbar:action").center());
        assert_eq!(
            take_requests(),
            vec![Net::Undo { id: "f1".into(), to: "ada/Work/2026".into(), from: "ada/Home/Budget.xlsx".into(), name: "Budget.xlsx".into() }]
        );
    }

    /// The browser run's order: pick a row, the folder list answers again (a refresh), then Move
    /// here. The pick survives, the move is asked for at once (a repaint, so the web app sends it
    /// without another mouse move), and `from` is the file's own path, which the server's
    /// still-there check compares with (a folder there made the real move fail with 409).
    #[test]
    fn move_after_a_refresh_sends_the_files_own_path() {
        let (mut h, t, _) = app(true);
        open_with_file(&mut h);
        press(&mut h, target(&t, "bar:place").center());
        take_requests();
        apply(&h.ctx, Reply::List(files()));
        h.run();
        press(&mut h, target(&t, "sheets:move:back").center());
        h.run();
        press(&mut h, target(&t, "sheets:move:row:Home").center());
        h.run();
        apply(&h.ctx, Reply::List(files()));
        h.run();
        press(&mut h, target(&t, "sheets:move:main").center());
        let sent = take_requests();
        assert_eq!(sent, vec![Net::Move { id: "f1".into(), to: "ada/Home".into(), from: "ada/Work/2026/Budget.xlsx".into() }]);
    }

    /// Card 310 data review (slice 4): ada's Budget into bob's shared "Holiday" sends no move
    /// until she answers "Change who owns it?"; Cancel moves nothing, Move sends it.
    #[test]
    fn another_owners_folder_asks_before_any_move() {
        let shared = serde_json::json!({
            "space": "ada",
            "files": [],
            "folders": ["ada", "ada/Work", "ada/Work/2026", "ada/Home", "~9/Holiday"],
            "folder_info": { "~9/Holiday": { "owner": "bob", "role": "editor" } },
            "shared": { "folders": ["~9/Holiday"] },
            "people": [{ "username": "bob", "name": "Bob" }]
        });
        for answer in ["sheets:move:owner:cancel", "sheets:move:owner:move"] {
            let (mut h, t, _) = app(true);
            open_with_file(&mut h);
            press(&mut h, target(&t, "bar:place").center());
            take_requests();
            apply(&h.ctx, Reply::Users([("bob".to_string(), "Bob Smith".to_string())].into()));
            apply(&h.ctx, Reply::List(shared.clone()));
            h.run();
            press(&mut h, target(&t, "sheets:move:back").center());
            h.run();
            press(&mut h, target(&t, "sheets:move:row:Holiday (shared by Bob)").center());
            h.run();
            press(&mut h, target(&t, "sheets:move:main").center());
            h.run();
            assert!(take_requests().iter().all(|n| !matches!(n, Net::Move { .. })), "no move request before the answer");
            assert!(h.query_by_label_contains("Change who owns it?").is_some(), "the owner question shows");
            assert!(
                test_state()["owner_ask"].as_str().is_some_and(|q| q.contains("Bob Smith") && !q.contains("bob")),
                "names the display name, not the username"
            );
            press(&mut h, target(&t, answer).center());
            h.run();
            let moves: Vec<Net> = take_requests().into_iter().filter(|n| matches!(n, Net::Move { .. })).collect();
            if answer.ends_with("cancel") {
                assert!(moves.is_empty(), "Cancel moves nothing");
                assert!(test_state()["open"] == false, "and closes the dialog");
            } else {
                assert_eq!(
                    moves,
                    vec![Net::Move { id: "f1".into(), to: "~9/Holiday".into(), from: "ada/Work/2026/Budget.xlsx".into() }],
                    "Move sends it"
                );
            }
        }
    }

    /// A move reply that comes after another file was opened is ignored (no Undo for the wrong file).
    #[test]
    fn a_late_move_reply_for_another_file_is_ignored() {
        let (mut h, _, _) = app(true);
        open_with_file(&mut h);
        sync(Some(("f2", "Other.xlsx", "ada/Home")));
        take_requests();
        apply(&h.ctx, Reply::Moved(Ok(("Budget.xlsx".into(), "ada/Home".into()))));
        h.run();
        assert_eq!(test_state()["undo"], false, "no Undo");
        assert!(h.query_by_label("Moved to Home").is_none(), "no toast");
    }

    /// Done when 3: after a `Moved{folder}` (another tab, or ours) the hover shows the new place.
    #[test]
    fn a_live_move_updates_the_hover_text() {
        let (mut h, _, _) = app(true);
        open_with_file(&mut h);
        assert_eq!(place().map(|p| p.text).as_deref(), Some("My files \u{203a} Work \u{203a} 2026"));
        sync(Some(("f1", "Budget.xlsx", "ada/Home")));
        assert_eq!(take_requests(), vec![Net::Place("f1".into())], "the folder changed: ask where it is now");
        apply(&h.ctx, Reply::Place(Ok(info("My files \u{203a} Home", true))));
        assert_eq!(place().map(|p| p.text).as_deref(), Some("My files \u{203a} Home"));
    }

    /// A viewer's click opens nothing (no Move).
    #[test]
    fn a_viewer_gets_no_move() {
        let (mut h, t, _) = app(true);
        open_with_file(&mut h);
        apply(&h.ctx, Reply::Place(Ok(info("Shared with me", false))));
        h.run();
        press(&mut h, target(&t, "bar:place").center());
        assert!(take_requests().is_empty(), "no folder list, no dialog");
    }
}
