//! People's own pictures (avatars): shown in place of the coloured letter wherever a person's
//! round icon is drawn, and the editor that sets yours (your icon › the pencil on the big
//! picture): choose a file, turn it, move and zoom it under a round mask, Save.
//!
//! The server keeps one small square picture per account (`api/avatar`); the file you choose is
//! sent with the chosen square and is not kept, here or there.

use std::cell::RefCell;
use std::collections::HashMap;

use egui::{Color32, RichText, Sense, Ui, pos2, vec2};
use serde_json::{Value as Json, json};

use crate::avatarcrop::{Crop, MAX_UPLOAD, MAX_ZOOM};
use crate::avatarretry::{due, judge, settle};
use crate::files::{Method, enc, fetch};
use crate::house;

/// The editor's square, and the biggest side the chosen picture is shown at.
const STAGE: f32 = 320.0;
const PREVIEW: u32 = 1280;
const TYPES: &str = "image/png,image/jpeg,image/webp,image/gif,image/bmp";
const UNREADABLE: &str = "This file isn't a picture Starbase can read. Use a PNG, JPEG, WebP, GIF or BMP picture.";
const TOO_BIG: &str = "That picture is over 10 MB. Choose a smaller one.";

/// What is known about one person's picture.
enum Pic {
    Asking,
    None,
    Have(egui::TextureHandle),
}

/// Answers from the network, the file chooser and the decoder.
enum Event {
    /// An answer about someone's picture; `probe` = it was the retry the queue handed out.
    Pic {
        who: String,
        got: Fetched,
        probe: bool,
    },
    Chosen {
        name: String,
        bytes: Vec<u8>,
        image: Option<egui::ColorImage>,
    },
    Saved,
    Removed,
    Error(String),
}

/// What asking the server for someone's picture brought.
enum Fetched {
    Image(egui::ColorImage),
    /// The server said they have none (or the file can't be read): remembered for this page.
    NoPicture,
    /// No answer, or an error: asked again through the reconnect queue.
    Failed,
}

/// The file being fitted.
struct Chosen {
    name: String,
    bytes: Vec<u8>,
    tex: egui::TextureHandle,
    crop: Crop,
}

#[derive(Default)]
struct Editor {
    open: bool,
    chosen: Option<Chosen>,
    busy: bool,
    error: Option<String>,
    /// How many pictures were saved or removed since the page loaded (for tests).
    saved: u32,
    removed: u32,
}

thread_local! {
    static PICS: RefCell<HashMap<String, Pic>> = RefCell::new(HashMap::new());
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static EDITOR: RefCell<Editor> = RefCell::new(Editor::default());
}

fn push(ctx: &egui::Context, e: Event) {
    EVENTS.with(|v| v.borrow_mut().push(e));
    ctx.request_repaint();
}

/// `username`'s picture, if they have one (asked for once, then remembered).
pub fn picture(ctx: &egui::Context, username: &str) -> Option<egui::TextureHandle> {
    if username.is_empty() || crate::account::me().is_none() {
        return None;
    }
    retry_due(ctx);
    let known = PICS.with(|p| {
        p.borrow().get(username).map(|p| match p {
            Pic::Have(t) => Some(t.clone()),
            Pic::Asking | Pic::None => None,
        })
    });
    if let Some(known) = known {
        return known;
    }
    PICS.with(|p| p.borrow_mut().insert(username.to_string(), Pic::Asking));
    ask(ctx, username.to_string(), false);
    None
}

/// Asks the server for `name`'s picture.
fn ask(ctx: &egui::Context, name: String, probe: bool) {
    let ctx = ctx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let answer = fetch(Method::Get, &format!("api/avatar/{}", enc(&name)), None, None).await;
        let got = match (judge(&answer.as_ref().map(|a| a.0).map_err(Clone::clone)), answer) {
            (Some(true), Ok((_, _, bytes))) => crate::home::decode_web(bytes, 256).await.map_or(Fetched::NoPicture, Fetched::Image),
            (Some(_), _) => Fetched::NoPicture,
            (None, _) => Fetched::Failed,
        };
        push(&ctx, Event::Pic { who: name, got, probe });
    });
}

/// Sends a waiting retry once its wait is over (called every frame a picture is drawn).
fn retry_due(ctx: &egui::Context) {
    if let Some(name) = due(ctx.input(|i| i.time)) {
        ask(ctx, name, true);
    }
}

/// A person's round icon: their picture, or the first letter of `name` on their colour.
pub fn show(ui: &mut Ui, username: &str, name: &str, colour: &str, size: f32) -> egui::Response {
    let pic = picture(ui.ctx(), username);
    starbase_design::account::avatar(ui, name, colour, pic.as_ref(), size)
}

/// Opens the editor (the pencil button, and the test hook's `account:avatar`).
pub fn open() {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        e.open = true;
        e.chosen = None;
        e.error = None;
        e.busy = false;
    });
}

/// The test hook's `account.avatar`: the editor and what it holds, and whether you have a picture.
pub fn test_state() -> Json {
    let mine = crate::account::me().map(|m| {
        PICS.with(|p| match p.borrow().get(&m.username) {
            Some(Pic::Have(_)) => "yes",
            Some(Pic::None) => "no",
            Some(Pic::Asking) | None => "asking",
        })
    });
    EDITOR.with(|e| {
        let e = e.borrow();
        json!({
            "editor": e.open,
            "mine": mine,
            "busy": e.busy,
            "error": e.error,
            "saved": e.saved,
            "removed": e.removed,
            "chosen": e.chosen.as_ref().map(|c| json!({
                "name": c.name,
                "bytes": c.bytes.len(),
                "size": c.tex.size(),
                "turns": c.crop.turns,
                "cx": c.crop.cx,
                "cy": c.crop.cy,
                "zoom": c.crop.zoom,
            })),
        })
    })
}

fn choose(ctx: &egui::Context) {
    let ctx = ctx.clone();
    crate::web::pick_picture(
        TYPES,
        Box::new(move |name, bytes| {
            if bytes.len() > MAX_UPLOAD {
                return push(&ctx, Event::Error(TOO_BIG.into()));
            }
            let ctx = ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let image = crate::home::decode_web(bytes.clone(), PREVIEW).await;
                push(&ctx, Event::Chosen { name, bytes, image });
            });
        }),
    );
}

fn send(ctx: &egui::Context, method: Method, url: String, body: Option<Vec<u8>>, done: fn() -> Event) {
    let ctx = ctx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let e = match fetch(method, &url, body, None).await {
            Ok((s, _, _)) if s < 400 => done(),
            Ok((413, _, _)) => Event::Error(TOO_BIG.into()),
            Ok((s, _, bytes)) => Event::Error(crate::home::said(&serde_json::from_slice(&bytes).unwrap_or_default(), s)),
            Err(e) => Event::Error(e),
        };
        push(&ctx, e);
    });
}

fn take_events(ctx: &egui::Context, ed: &mut Editor) {
    let me = crate::account::me().map(|m| m.username).unwrap_or_default();
    for e in EVENTS.with(|v| std::mem::take(&mut *v.borrow_mut())) {
        match e {
            Event::Pic { who, got, probe } => {
                let (wait, again) = settle(&who, matches!(got, Fetched::Failed), probe, ctx.input(|i| i.time));
                let pic = match got {
                    Fetched::Image(i) => Pic::Have(ctx.load_texture(format!("avatar:{who}"), i, egui::TextureOptions::LINEAR)),
                    Fetched::NoPicture => Pic::None,
                    Fetched::Failed => Pic::Asking,
                };
                PICS.with(|p| p.borrow_mut().insert(who, pic));
                if let Some(wait) = wait {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait + 0.01));
                }
                for name in again {
                    ask(ctx, name, false);
                }
            }
            Event::Chosen { name, bytes, image } => match image {
                Some(i) if ed.open => {
                    let tex = ctx.load_texture("avatar:chosen", i, egui::TextureOptions::LINEAR);
                    ed.chosen = Some(Chosen { name, bytes, tex, crop: Crop::default() });
                    ed.error = None;
                }
                Some(_) => {}
                None => ed.error = Some(UNREADABLE.into()),
            },
            Event::Saved | Event::Removed => {
                // The chosen file is dropped here; your picture is asked for afresh.
                let (saved, removed) = if ed.chosen.is_some() { (ed.saved + 1, ed.removed) } else { (ed.saved, ed.removed + 1) };
                *ed = Editor { saved, removed, ..Editor::default() };
                PICS.with(|p| p.borrow_mut().remove(&me));
            }
            Event::Error(why) => {
                ed.busy = false;
                ed.error = Some(why);
            }
        }
    }
}

/// The chosen picture in the editor's square: drag to move, scroll to zoom; everything outside
/// the circle is darkened, so the circle shows the picture as it will look.
fn stage(ui: &mut Ui, c: &mut Chosen) {
    let [w, h] = c.tex.size().map(|v| v as f32);
    let (rect, r) = ui.allocate_exact_size(vec2(STAGE, STAGE), Sense::click_and_drag());
    house::target(ui.ctx(), "avatar:stage", rect);
    if r.dragged() {
        let d = r.drag_delta() / STAGE;
        c.crop.drag(d.x, d.y, w, h);
    }
    if r.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            c.crop.zoom *= (scroll / 200.0).exp();
        }
    }
    c.crop.tidy(w, h);
    let p = ui.painter_at(rect);
    let mut mesh = egui::Mesh::with_texture(c.tex.id());
    let at = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    for (pos, (u, v)) in at.into_iter().zip(c.crop.corners(w, h)) {
        mesh.vertices.push(egui::epaint::Vertex { pos, uv: pos2(u, v), color: Color32::WHITE });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
    // The mask: from the circle out to the square's edge, all the way round.
    let (centre, radius, steps) = (rect.center(), STAGE / 2.0, 96u32);
    let mut mask = egui::Mesh::default();
    let dark = Color32::from_black_alpha(150);
    for i in 0..=steps {
        let a = i as f32 / steps as f32 * std::f32::consts::TAU;
        let dir = vec2(a.cos(), a.sin());
        let out = radius / dir.x.abs().max(dir.y.abs());
        mask.colored_vertex(centre + dir * radius, dark);
        mask.colored_vertex(centre + dir * out, dark);
        if i > 0 {
            let n = i * 2;
            mask.add_triangle(n - 2, n - 1, n);
            mask.add_triangle(n - 1, n + 1, n);
        }
    }
    p.add(egui::Shape::mesh(mask));
    p.circle_stroke(centre, radius - 0.5, egui::Stroke::new(1.5, Color32::WHITE));
    r.on_hover_cursor(egui::CursorIcon::Grab);
}

/// The editor's dialog; also takes in the answers (call every frame).
pub fn editor_ui(ctx: &egui::Context) {
    let mut ed = EDITOR.with(|e| std::mem::take(&mut *e.borrow_mut()));
    take_events(ctx, &mut ed);
    let me = crate::account::me();
    if let (true, Some(me)) = (ed.open, me) {
        let has = matches!(test_mine(&me.username), Some(true));
        let mut close = false;
        let mut act = None;
        let mut pick = false;
        house::dialog(ctx, "starbase_avatar", STAGE + 2.0 * house::XL, "Your picture", Some(&mut close), |ui| {
            ui.vertical_centered(|ui| match &mut ed.chosen {
                None => {
                    show(ui, &me.username, &me.name, &me.colour, 160.0);
                    house::gap(ui);
                    let r = ui.add(house::secondary(if has { "Choose a new picture…" } else { "Choose a picture…" }));
                    house::target(ui.ctx(), "avatar:choose", r.rect);
                    pick = r.clicked();
                    ui.add_space(house::S);
                    house::note(ui, "A PNG, JPEG, WebP, GIF or BMP picture, up to 10 MB. Only the small round picture is kept.");
                }
                Some(c) => {
                    stage(ui, c);
                    ui.add_space(house::M);
                    let [w, h] = c.tex.size().map(|v| v as f32);
                    ui.horizontal(|ui| {
                        house::note(ui, "Zoom");
                        // The shared slider on the light dialog: a light-grey rail, the house green fill.
                        let r = starbase_design::ui::Slider::new("Zoom", 1.0, MAX_ZOOM)
                            .fill(starbase_design::ui::Fill::Left)
                            .width(130.0)
                            .colours(starbase_design::ui::Look::LIGHT.edge, house::GREEN)
                            .show(ui, &mut c.crop.zoom);
                        house::target(ui.ctx(), "avatar:zoom", r.rect);
                        for (label, name, clockwise) in [("Turn left", "avatar:turn-left", false), ("Turn right", "avatar:turn-right", true)] {
                            let r = ui.add(house::secondary(label));
                            house::target(ui.ctx(), name, r.rect);
                            if r.clicked() {
                                c.crop.turn(clockwise, w, h);
                            }
                        }
                    });
                    c.crop.tidy(w, h);
                    ui.add_space(house::S);
                    house::note(ui, "Drag the picture to move it. The circle shows how it will look.");
                    let r = ui.link(RichText::new("Choose another picture…").size(house::NOTE)).on_hover_cursor(egui::CursorIcon::Default);
                    house::target(ui.ctx(), "avatar:choose", r.rect);
                    pick = r.clicked();
                }
            });
            if let Some(e) = &ed.error {
                ui.add_space(house::S);
                ui.add(starbase_design::ui::copyable(RichText::new(e).size(house::NOTE).color(house::ERROR)));
            }
            let labels: &[&str] = match (&ed.chosen, has) {
                (Some(_), _) => &["Cancel", "Save"],
                (None, true) => &["Remove picture", "Done"],
                (None, false) => &["Done"],
            };
            act = house::actions(ui, labels).map(|i| labels[i]);
        });
        if pick && !ed.busy {
            choose(ctx);
        }
        match act {
            _ if close => ed.open = false,
            Some("Cancel" | "Done") => ed.open = false,
            Some("Save") if !ed.busy => {
                if let Some(c) = &ed.chosen {
                    ed.busy = true;
                    ed.error = None;
                    send(ctx, Method::Post, format!("api/avatar?{}", c.crop.query()), Some(c.bytes.clone()), || Event::Saved);
                }
            }
            Some("Remove picture") if !ed.busy => {
                ed.busy = true;
                ed.error = None;
                send(ctx, Method::Delete, "api/avatar".into(), None, || Event::Removed);
            }
            _ => {}
        }
        if !ed.open {
            // Closing drops the chosen file.
            ed.chosen = None;
            ed.error = None;
        }
    }
    EDITOR.with(|e| *e.borrow_mut() = ed);
}

/// Whether `username` has a picture, once known.
fn test_mine(username: &str) -> Option<bool> {
    PICS.with(|p| match p.borrow().get(username) {
        Some(Pic::Have(_)) => Some(true),
        Some(Pic::None) => Some(false),
        Some(Pic::Asking) | None => None,
    })
}
