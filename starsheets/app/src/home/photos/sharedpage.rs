//! Card 316 step 4: Photos' "Shared with me" page (`Tab::Shared`), opened by the heading in the
//! side menu. It reads `GET api/photos/shared` and lists FOLDERS (open in the Library), ALBUMS
//! (open as an album) and PHOTOS (single pictures and videos shared on their own; the viewer
//! opens them looking only). Nothing here touches All photos, People, Places or Moments.
//! Targets: `shared:folder:<name>`, `shared:photo:<i>`; the states use the Drive page's parts.

use super::albums::{Card, cards};
use super::{Got, Hit, PhotoMode, justify};
use crate::house;
use crate::store::{Backend, Method};
use crate::theme;
use egui::{Rect, Sense, Ui, vec2};
use serde_json::Value as Json;

/// The server's page of what is shared with me.
pub(super) const ROUTE: &str = "api/photos/shared";

/// Where the page is in reading the route.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum Load {
    /// Not asked yet (also: asked again, "Try again" or every time the page is opened).
    #[default]
    Idle,
    Loading,
    Failed(String),
    Ready,
}

/// One folder shared with me.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SharedFolder {
    pub path: String,
    pub name: String,
    pub owner_name: String,
    pub role: String,
    /// Pictures in it, when the server has indexed it (`None` shows "…").
    pub count: Option<u64>,
}

#[derive(Default)]
pub(super) struct Shared {
    pub load: Load,
    pub folders: Vec<SharedFolder>,
    pub albums: Vec<Card>,
    /// Owner's name and role for each single picture, parallel to `PhotoMode::pics` on this page.
    pub who: Vec<(String, String)>,
    /// A folder row was clicked: the screen opens it in the Library under the heading.
    pub open_folder: Option<String>,
}

/// "Can edit" / "Can view" for a share's role.
pub(super) fn role_words(role: &str) -> &'static str {
    if starbase_design::Role::parse(role).is_some_and(|r| r.can_edit()) { "Can edit" } else { "Can view" }
}

impl PhotoMode {
    /// The answer of `api/photos/shared` (or why it failed).
    pub(super) fn take_shared(&mut self, r: Result<Json, String>) {
        let v = match r {
            Ok(v) => v,
            Err(e) => {
                self.shared.load = Load::Failed(e);
                return;
            }
        };
        let s = |x: &Json, k: &str| x[k].as_str().unwrap_or("").to_string();
        self.shared.folders = v["folders"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| SharedFolder {
                path: s(f, "folder"),
                name: s(f, "name"),
                owner_name: s(f, "owner_name"),
                role: s(f, "role"),
                count: f["count"].as_u64(),
            })
            .collect();
        self.shared.albums = cards(&v, "albums");
        let list = Json::Array(
            v["photos"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| {
                    let mut p = p.clone();
                    p["width"] = p["w"].clone();
                    p["height"] = p["h"].clone();
                    p["media"] = p["type"].clone();
                    p
                })
                .collect(),
        );
        self.shared.who = list.as_array().into_iter().flatten().map(|p| (s(p, "owner_name"), s(p, "role"))).collect();
        self.pics = Self::parse_pics(&serde_json::json!({ "photos": list })).into();
        self.shared.load = Load::Ready;
    }

    /// Asks the server for the page (once per opening).
    fn ask_shared(&mut self, ctx: &egui::Context, store: &Backend) {
        self.shared.load = Load::Loading;
        let (inbox, ctx2) = (self.library_inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Get,
            ROUTE,
            None,
            Box::new(move |a| {
                let r = match a {
                    Ok((200, b)) => Ok(serde_json::from_slice(&b).unwrap_or_default()),
                    Ok((s, b)) => Err(super::said(&serde_json::from_slice(&b).unwrap_or_default(), s)),
                    Err(e) => Err(e),
                };
                PhotoMode::push(&inbox, &ctx2, Got::Shared(r));
            }),
        );
    }

    /// The page: title, then loading / failed / empty / the three sections.
    pub(super) fn shared_ui(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        if self.shared.load == Load::Idle {
            self.ask_shared(&ctx, store);
        }
        house::page_title_row(ui, "shared", "Shared with me", |_| {});
        ui.add_space(house::S);
        match self.shared.load.clone() {
            Load::Idle | Load::Loading => crate::home::items::loading_page(ui, "what\u{2019}s shared with you"),
            Load::Failed(why) => {
                let icon = crate::icons::icon_in("cloud_off", theme::look().dim);
                let line = format!("{} Check your connection, then try again.", crate::home::items::sentence(&why));
                let page =
                    starbase_design::ui::error_page(ui, theme::look(), icon, "Couldn\u{2019}t load what\u{2019}s shared with you", &line, None);
                for (n, r) in &page.targets {
                    house::target(&ctx, n, *r);
                }
                if page.buttons[0].clicked() {
                    self.shared.load = Load::Idle;
                    ctx.request_repaint();
                }
            }
            Load::Ready => {
                if self.shared.folders.is_empty() && self.shared.albums.is_empty() && self.pics.is_empty() {
                    house::empty_page(
                        ui,
                        "folder_shared",
                        "Nothing is shared with you yet",
                        "When someone shares a folder, file or album with you, it shows here.",
                        false,
                        false,
                    );
                    house::target(&ctx, "shared:empty", ui.min_rect());
                } else {
                    self.shared_sections(ui, store);
                }
            }
        }
    }

    fn shared_sections(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        let width = (ui.available_width() - house::SCROLL_ROOM).max(80.0);
        let (_, cw) = starbase_design::virt::fill_row(width, 260.0, house::M);
        let (folders, albums) = (self.shared.folders.clone(), self.shared.albums.clone());
        let mut open_album = None;
        let mut hit = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if !folders.is_empty() {
                house::section_caps(ui, "FOLDERS");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(house::M, house::M);
                    for f in &folders {
                        if folder_row(ui, &ctx, f, cw) {
                            self.shared.open_folder = Some(f.path.clone());
                        }
                    }
                });
                ui.add_space(house::XL);
            }
            if !albums.is_empty() {
                house::section_caps(ui, "ALBUMS");
                let (_, aw) = starbase_design::virt::fill_row(width, super::albums::CARD_W, house::L);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(house::L, house::L);
                    for c in &albums {
                        if self.card_ui(ui, &ctx, store, c, aw) {
                            open_album = Some(c.clone());
                        }
                    }
                });
                ui.add_space(house::XL);
            }
            if !self.pics.is_empty() {
                house::section_caps(ui, "PHOTOS");
                hit = self.shared_grid(ui, &ctx, store, width);
            }
        });
        if let Some(c) = open_album {
            self.open_card(&ctx, store, c);
        }
        // A click or double-click opens the viewer (it looks only, `guest()`); nothing else acts here.
        if let Some((i, Hit::Click(false) | Hit::Double)) = hit {
            self.viewer = Some(super::Viewer::new(i, self.pics.len()));
        }
    }

    /// The single pictures as justified rows with lazy thumbnails.
    fn shared_grid(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, width: f32) -> Option<(usize, Hit)> {
        let ratios: Vec<f32> = self.pics.iter().map(|p| self.ratio_of(p)).collect();
        let rows = justify::rows(&ratios, width, justify::target_for(width), super::GAP);
        let (tops, total) = justify::offsets(&rows, super::GAP);
        let (_, area) = ui.allocate_space(vec2(width, total));
        let mut hit = None;
        for (row, top) in rows.iter().zip(&tops) {
            let mut x = 0.0;
            for (i, r) in ratios.iter().enumerate().take(row.end).skip(row.start) {
                let w = r * row.height;
                let rect = Rect::from_min_size(area.min + vec2(x, *top), vec2(w, row.height));
                x += w + super::GAP;
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                if let Some(h) = self.tile_ui(ui, ctx, store, i, rect) {
                    hit = Some((i, h));
                }
                house::target(ctx, &format!("shared:photo:{i}"), rect);
            }
        }
        hit
    }

    /// For the test hook and tests: the page's state in words.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(super) fn shared_state(&self) -> Json {
        let state = match &self.shared.load {
            Load::Idle => "idle",
            Load::Loading => "loading",
            Load::Failed(_) => "failed",
            Load::Ready => "ready",
        };
        serde_json::json!({
            "state": state,
            "folders": self.shared.folders.iter().map(|f| &f.name).collect::<Vec<_>>(),
            "albums": self.shared.albums.iter().map(|c| &c.name).collect::<Vec<_>>(),
            "photos": self.pics.iter().map(|p| &p.name).collect::<Vec<_>>(),
        })
    }
}

/// One folder row: name, "person · Can view", and the number of pictures. True when clicked.
fn folder_row(ui: &mut Ui, ctx: &egui::Context, f: &SharedFolder, w: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 52.0), Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 12, if resp.hovered() { theme::hover() } else { egui::Color32::from_gray(0x30) });
    if let Some(i) = crate::icons::icon_in("folder_shared", theme::text()) {
        i.paint_at(ui, Rect::from_center_size(rect.left_center() + vec2(24.0, 0.0), vec2(22.0, 22.0)));
    }
    let count = f.count.map_or("\u{2026}".to_string(), |n| n.to_string());
    let cr =
        p.text(rect.right_center() - vec2(14.0, 0.0), egui::Align2::RIGHT_CENTER, count, egui::FontId::proportional(house::NOTE), theme::text_dim());
    // A long name ends in "…" before the count instead of running under it.
    let mut job = egui::text::LayoutJob::simple_singleline(f.name.clone(), egui::FontId::proportional(house::BODY), theme::text());
    job.wrap = egui::text::TextWrapping::truncate_at_width((cr.left() - 12.0 - (rect.left() + 48.0)).max(20.0));
    p.galley(rect.left_top() + vec2(48.0, 9.0), p.layout_job(job), theme::text());
    let who = format!("{} \u{b7} {}", f.owner_name, role_words(&f.role));
    p.text(rect.left_top() + vec2(48.0, 29.0), egui::Align2::LEFT_TOP, who, egui::FontId::proportional(house::NOTE), theme::text_dim());
    house::target(ctx, &format!("shared:folder:{}", f.name), rect);
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::Home;
    use crate::home::photos::albums::Tab;
    use egui_kittest::{Harness, kittest::Queryable};
    use serde_json::json;

    fn page(load: impl FnOnce(&mut PhotoMode)) -> Harness<'static, Home> {
        let mut home = Home { accounts: true, space: "bob".into(), ..Default::default() };
        home.photos.on = true;
        home.photos.go(Tab::Shared);
        load(&mut home.photos);
        let mut h = Harness::builder().with_size(vec2(1100.0, 800.0)).build_ui_state(
            |ui, h: &mut Home| {
                ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                h.photos.shared_ui(ui, &h.store);
            },
            home,
        );
        h.run_steps(4);
        h
    }

    fn answer() -> Json {
        json!({
            "folders": [{"folder": "sam/Duplicates test", "name": "Duplicates test", "owner": "sam", "owner_name": "Sam", "role": "viewer", "count": 3, "cover": null}],
            "albums": [{"id": "a1", "name": "Christmas 2025", "owner": "sam", "owner_name": "Sam", "count": 2, "role": "viewer"}],
            "photos": [{"id": "p1", "name": "Beach.jpg", "owner": "sam", "owner_name": "Sam", "role": "viewer", "type": "image/jpeg", "w": 400, "h": 300, "v": "t1"}],
            "next": null
        })
    }

    fn click(h: &mut Harness<'_, Home>, target: &str) {
        let c = crate::house::targets(&h.ctx).get(target).unwrap_or_else(|| panic!("missing target {target}")).clone();
        let at = egui::pos2(c[0].as_f64().expect("x") as f32, c[1].as_f64().expect("y") as f32);
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(3);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            h.run_steps(3);
        }
    }

    /// Card 316 S4: the list shows FOLDERS, ALBUMS and PHOTOS; the tile opens the viewer, which
    /// looks only (no Edit, no Move to bin); the pictures are not the library's.
    #[test]
    fn kittest_card316_s4_list_sections_and_read_only_viewer() {
        let mut h = page(|p| p.take_shared(Ok(answer())));
        let _ = h.get_by_label("FOLDERS");
        let _ = h.get_by_label("ALBUMS");
        let _ = h.get_by_label("PHOTOS");
        let t = crate::house::targets(&h.ctx);
        assert!(t.get("shared:folder:Duplicates test").is_some(), "the folder row");
        assert!(t.get("album-card:Christmas 2025").is_some(), "the album card");
        assert!(t.get("shared:photo:0").is_some(), "the photo tile");
        click(&mut h, "shared:photo:0");
        let pm = &h.state().photos;
        assert!(pm.viewer.is_some(), "the tile opens the viewer");
        assert_eq!(pm.guest(), Some(false), "looking only");
        let keys = crate::home::viewer::bar_keys(pm.guest(), false, false, true);
        assert!(!keys.contains(&"edit") && !keys.contains(&"bin"), "no Edit and no Move to bin: {keys:?}");
        assert_eq!(pm.shared_state()["photos"], json!(["Beach.jpg"]));
    }

    /// A click on a folder row asks the screen to open it in the Library.
    #[test]
    fn kittest_card316_s4_folder_row_opens_the_folder() {
        let mut h = page(|p| p.take_shared(Ok(answer())));
        click(&mut h, "shared:folder:Duplicates test");
        assert_eq!(h.state().photos.shared.open_folder.as_deref(), Some("sam/Duplicates test"));
    }

    /// Loading, failed (with Try again), empty each say so.
    #[test]
    fn kittest_card316_s4_loading_failed_and_empty_states() {
        let h = page(|p| p.shared.load = Load::Loading);
        let _ = h.get_by_label_contains("what\u{2019}s shared with you\u{2026}");
        let mut h = page(|p| p.take_shared(Err("offline".into())));
        let _ = h.get_by_label("Couldn\u{2019}t load what\u{2019}s shared with you");
        assert_eq!(h.state().photos.shared_state()["state"], "failed");
        click(&mut h, "page:error:retry");
        assert_eq!(h.state().photos.shared.load, Load::Loading, "Try again asks again");
        let h = page(|p| p.take_shared(Ok(json!({"folders": [], "albums": [], "photos": [], "next": null}))));
        let _ = h.get_by_label("Nothing is shared with you yet");
    }
}
