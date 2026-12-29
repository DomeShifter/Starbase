//! The home screen's "Sharing" view: every file and folder of mine that other people, or anyone
//! with a link, can open right now, with who has it, the Share dialog one click away, and a way to
//! stop sharing. The server sends each row's share only to its owner (sharing.rs `my_share`).

use super::*;

/// My own share of a file or folder, as the file list gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct MyShare {
    /// (username, "view" | "comment" | "edit"), in the order they were added.
    pub people: Vec<(String, String)>,
    /// What anyone signed in with the link may do ("none": restricted).
    pub link: String,
    /// A public link (no sign-in) that still works.
    pub public: bool,
    /// When each person was given access (Unix seconds; the screen shows the local day); no entry for shares made before it was recorded.
    pub since: std::collections::BTreeMap<String, f64>,
    /// When "anyone signed in with the link" was turned on (None = not recorded).
    pub link_since: Option<f64>,
    /// When the public link was made (None = not recorded), and the day it ends ("" = no end).
    pub public_since: Option<f64>,
    pub public_ends: String,
    /// The server said who has it: until then nothing is said about nobody.
    pub known: bool,
}

fn since_of(v: &Json) -> std::collections::BTreeMap<String, f64> {
    v["people"].as_array().into_iter().flatten().filter_map(|p| Some((p["username"].as_str()?.to_string(), p["since"].as_f64()?))).collect()
}

fn text_of(v: &Json) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn can(role: &str) -> &'static str {
    match role {
        "edit" => "can change",
        "comment" => "can comment",
        _ => "can view",
    }
}

impl MyShare {
    /// From the list's `sharing` value; None when it's absent or shares nothing.
    pub fn parse(v: &Json) -> Option<MyShare> {
        let s = MyShare {
            people: v["people"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| Some((p["username"].as_str()?.to_string(), p["role"].as_str()?.to_string())))
                .collect(),
            link: v["link"].as_str().filter(|l| matches!(*l, "view" | "comment" | "edit")).unwrap_or("none").to_string(),
            public: v["public"].as_bool().unwrap_or(false),
            since: since_of(v),
            link_since: v["link_since"].as_f64(),
            public_since: v["public_since"].as_f64(),
            public_ends: text_of(&v["public_ends"]),
            known: true,
        };
        (!s.people.is_empty() || s.link != "none" || s.public).then_some(s)
    }

    /// From the item's sharing reply (`api/…/sharing`): the people other than the owner, the
    /// link and the public link (`{ "on": … }` there).
    pub fn from_access(v: &Json) -> MyShare {
        MyShare {
            people: v["people"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|p| p["role"].as_str().and_then(starbase_design::Role::parse) != Some(starbase_design::Role::Owner))
                .filter_map(|p| Some((p["username"].as_str()?.to_string(), p["role"].as_str()?.to_string())))
                .collect(),
            link: v["link"].as_str().filter(|l| matches!(*l, "view" | "comment" | "edit")).unwrap_or("none").to_string(),
            public: v["public"].as_bool().or_else(|| v["public"]["on"].as_bool()).unwrap_or(false),
            since: since_of(v),
            link_since: v["link_since"].as_f64(),
            public_since: v["public"]["since"].as_f64(),
            public_ends: text_of(&v["public"]["expires"]),
            known: v.is_object(),
        }
    }

    /// One line saying who has it: "Bob (can change), Ann (can view) · Anyone signed in with the
    /// link can view · Public link (no sign-in needed)".
    pub fn summary(&self, name: impl Fn(&str) -> String) -> String {
        let mut parts = Vec::new();
        if !self.people.is_empty() {
            parts.push(self.people.iter().map(|(u, r)| format!("{} ({})", name(u), can(r))).collect::<Vec<_>>().join(", "));
        }
        if self.link != "none" {
            parts.push(format!("Anyone signed in with the link {}", can(&self.link)));
        }
        if self.public {
            parts.push("Public link (no sign-in needed)".to_string());
        }
        parts.join(" · ")
    }

    /// What "Stop sharing" sends to the item's sharing address: everyone off, both links off.
    /// `everyone` also takes off somebody added since this list was read (card 471); the names go
    /// along for the item's Activity.
    pub fn stop_body(&self) -> Json {
        let people: serde_json::Map<String, Json> = self.people.iter().map(|(u, _)| (u.clone(), Json::from("remove"))).collect();
        serde_json::json!({ "people": people, "everyone": "remove", "link": "none", "public": { "on": false } })
    }
}

/// The key a row goes by in the test hook and in its target names: a file's id, a folder's path.
fn key_of(item: &Item) -> &str {
    match item {
        Item::File(k) => k,
        Item::Folder(k) => k,
    }
}

impl Home {
    /// The rows of the view, in the order shown: (item, name, its share).
    fn sharing_rows(&self) -> Vec<(Item, String, MyShare)> {
        let (folders, files) = self.contents();
        let folders = folders.iter().filter_map(|f| Some((Item::Folder(f.into()), self.folder_label(&f.path), f.sharing.clone()?)));
        let files = files.iter().filter_map(|f| Some((Item::File(f.id.clone()), f.name.clone(), f.sharing.clone()?)));
        folders.chain(files).collect()
    }

    pub(super) fn sharing_names(&self, s: &MyShare) -> String {
        s.summary(|u| self.person(u))
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // the test hook is the browser's
    pub(super) fn sharing_test_state(&self) -> Json {
        if self.view != Some(View::Sharing) {
            return Json::Null;
        }
        let rows: Vec<Json> = self
            .sharing_rows()
            .iter()
            .map(|(item, name, s)| {
                serde_json::json!({
                    "kind": if matches!(item, Item::Folder(_)) { "folder" } else { "file" },
                    "key": key_of(item),
                    "name": name,
                    "with": self.sharing_names(s),
                    "people": s.people.iter().map(|(u, r)| serde_json::json!({ "username": u, "role": r })).collect::<Vec<_>>(),
                    "link": s.link,
                    "public": s.public,
                })
            })
            .collect();
        serde_json::json!({ "rows": rows, "confirm_stop": self.panel.confirm_stop.as_ref().map(key_of) })
    }

    /// The Sharing page (card 236): Drive's own list with Name, Who has access, Location and Last
    /// modified; no buttons on the rows. A click selects the item and opens Drive's panel on its
    /// Sharing tab, where it is changed; while the panel is open only Name and Who show.
    pub(super) fn sharing_ui(&mut self, ui: &mut Ui) {
        let rows = self.sharing_rows();
        let note = match rows.len() {
            0 => "Your files and folders that other people can open right now.".to_string(),
            n => format!("{n} of your files and folders that other people can open."),
        };
        house::note(ui, &note);
        ui.add_space(house::S);
        let w = ui.available_width() - 8.0;
        let cols = sharing_columns(w, self.details.is_some());
        let (h, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
        for (label, x, _) in &cols {
            let x = if *label == "Name" { x + 44.0 } else { *x };
            ui.painter().text(
                h.left_center() + vec2(x, 0.0),
                Align2::LEFT_CENTER,
                *label,
                FontId::proportional(starbase_design::current::text::LIST_META),
                theme::text_dim(),
            );
        }
        ui.painter().hline(h.x_range(), h.bottom(), Stroke::new(1.0, theme::divider()));
        let look = crate::theme::look();
        let ctx = ui.ctx().clone();
        let mut clicked_item = false;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if rows.is_empty() {
                let text = if self.loading && !self.list_flight.known {
                    "Loading…"
                } else {
                    "You aren't sharing anything right now. Right-click a file or folder and choose Share… to share it; it then shows here."
                };
                ui.add_space(house::XL);
                ui.label(RichText::new(text).size(house::BODY).color(theme::text_dim()));
            }
            for (item, name, share) in rows.clone() {
                let key = key_of(&item).to_string();
                let (r, resp) = ui.allocate_exact_size(vec2(w, ROW), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                house::target(ui.ctx(), &format!("sharing:row:{key}"), r);
                let p = ui.painter().clone();
                if let Some(fill) = row_fill(self.selected.contains(&item), resp.hovered()) {
                    p.rect_filled(r, 6, fill);
                }
                let icon_rect = Rect::from_center_size(r.left_center() + vec2(20.0, 0.0), vec2(20.0, 20.0));
                let (location, modified) = match &item {
                    Item::Folder(path) => {
                        if let Some(f) = self.folder(path).cloned() {
                            folder_icon(ui, &f, icon_rect);
                        }
                        (self.place(parent_of(path)), self.folder_stats(path).0)
                    }
                    Item::File(id) => {
                        if let Some(img) = crate::icons::icon(super::items::kind_icon(&name)) {
                            img.paint_at(ui, icon_rect);
                        }
                        self.file(id).map_or((String::new(), 0), |f| (self.place(&f.folder), f.modified))
                    }
                };
                let (_, nx, nw) = cols[0];
                let shown = if matches!(item, Item::File(_)) { super::items::shown_name(&name) } else { &name };
                let marked = if matches!(item, Item::File(_)) { name.as_str() } else { "" };
                let room = nw - 44.0 - house::M - super::items::mark_room(&p, marked);
                let g = super::items::one_line(&p, shown.to_string(), 14.0, theme::text(), room);
                let end = r.left() + nx + 44.0 + g.size().x;
                p.galley(r.left_center() + vec2(nx + 44.0, -g.size().y / 2.0), g, theme::text());
                super::items::template_mark(ui, marked, end, r.center().y, theme::text_dim());
                // Who has access: avatars, the link tags, then the names (never cut with "…").
                let (_, wx, ww) = cols[1];
                let names: Vec<String> = share.people.iter().map(|(u, _)| self.person(u)).collect();
                let mut x = r.left() + wx;
                let used = starbase_design::ui::avatar_stack(&p, look, egui::pos2(x, r.center().y), &names, 3, 24.0);
                if used > 0.0 {
                    x += used + house::S;
                }
                for public in [false, true] {
                    if (public && share.public) || (!public && share.link != "none") {
                        x = starbase_design::ui::access_tag(&p, look, egui::pos2(x, r.center().y), public).right() + house::S;
                    }
                }
                let one_role = (share.people.len() == 1).then(|| can(&share.people[0].1));
                let line = starbase_design::ui::names_line(&p, &names, one_role, r.left() + wx + ww - x - house::M);
                p.text(
                    egui::pos2(x, r.center().y),
                    Align2::LEFT_CENTER,
                    line,
                    FontId::proportional(starbase_design::current::text::LIST_META),
                    theme::text_dim(),
                );
                for (i, text) in [(2, location), (3, if modified > 0 { ago(modified) } else { String::new() })] {
                    if let Some((_, cx, cw)) = cols.get(i) {
                        let g = super::items::one_line(&p, text, 13.0, theme::text_dim(), cw - house::M);
                        p.galley(r.left_center() + vec2(*cx, -g.size().y / 2.0), g, theme::text_dim());
                    }
                }
                let resp = resp.on_hover_text(format!("{name}\n{}", self.sharing_names(&share)));
                self.interact(ui, &item, &resp, &mut clicked_item);
                if resp.clicked() && self.selected == [item.clone()] {
                    self.open_panel(&ctx, item.clone(), super::panel::TAB_SHARING);
                }
            }
        });
    }
}

/// The Sharing list's columns: (header, x, width). With the panel open, or on a narrow page, only
/// Name and Who has access, so neither is cut short.
pub(super) fn sharing_columns(w: f32, panel_open: bool) -> Vec<(&'static str, f32, f32)> {
    if panel_open || w < 640.0 {
        let name = (w * 0.42).round();
        vec![("Name", 0.0, name), ("Who has access", name, w - name)]
    } else {
        let (name, who, loc) = ((w * 0.3).round(), (w * 0.4).round(), (w * 0.15).round());
        vec![
            ("Name", 0.0, name),
            ("Who has access", name, who),
            ("Location", name + who, loc),
            ("Last modified", name + who + loc, w - name - who - loc),
        ]
    }
}

/// A Sharing row's background: Drive's selected colour (dark in the dark look, like the grid's
/// tiles), the hover colour, or none.
fn row_fill(selected: bool, hovered: bool) -> Option<egui::Color32> {
    if selected {
        Some(theme::drive_selection())
    } else if hovered {
        Some(theme::menu_hover())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};
    use serde_json::json;

    /// Opens the Stop sharing dialog for one shared file and presses `button`; returns what is left.
    fn answer(button: &str) -> Home {
        let share = MyShare { people: vec![("bob".into(), "edit".into())], link: "none".into(), public: false, ..Default::default() };
        let mut home = Home::default();
        home.files = vec![FileRow { id: "f1".into(), name: "plan.txt".into(), folder: "ada".into(), sharing: Some(share), ..Default::default() }];
        home.details = Some((Item::File("f1".into()), None));
        home.panel.confirm_stop = Some(Item::File("f1".into()));
        let mut h =
            Harness::builder().with_size(egui::vec2(700.0, 500.0)).build_ui_state(|ui, home: &mut Home| home.stop_sharing_dialog(ui.ctx()), home);
        h.run();
        let _ = h.get_by_label("Stop sharing?");
        h.get_by_label(button).click();
        h.run();
        h.run();
        h.into_state()
    }

    #[test]
    fn stop_sharing_asks_in_a_dialog_cancel_keeps_it_the_red_button_goes_ahead() {
        assert!(answer("Cancel").panel.confirm_stop.is_none(), "Cancel closes the dialog");
        assert!(answer("Stop sharing").panel.confirm_stop.is_none(), "the red button answers it");
    }

    /// The Sharing list (card 236): no buttons on any row, a click opens the panel on Sharing, and
    /// the Location and Last modified columns drop out while it is open.
    #[test]
    fn kittest_sharing_rows_have_no_buttons_and_a_click_opens_the_panel() {
        let mut home = Home { view: Some(View::Sharing), ..Default::default() };
        let share = MyShare { people: vec![("bob".into(), "edit".into())], link: "view".into(), public: false, ..Default::default() };
        home.files = vec![FileRow { id: "f1".into(), name: "plan.txt".into(), folder: "ada".into(), sharing: Some(share), ..Default::default() }];
        let mut h = Harness::builder().with_size(egui::vec2(1100.0, 500.0)).build_ui_state(|ui, home: &mut Home| home.sharing_ui(ui), home);
        h.run();
        for gone in ["Manage", "Stop sharing"] {
            assert!(h.query_by_label(gone).is_none(), "no {gone} button on the row");
        }
        assert!(h.state().details.is_none());
        h.get_by_label("plan.txt").click();
        h.run();
        let home = h.state();
        assert_eq!(home.details.as_ref().map(|d| d.0.clone()), Some(Item::File("f1".into())), "the click opened the panel");
        assert_eq!(home.panel.tab, super::super::panel::TAB_SHARING);
        let heads = |open| sharing_columns(1000.0, open).into_iter().map(|c| c.0).collect::<Vec<_>>();
        assert_eq!(heads(false), ["Name", "Who has access", "Location", "Last modified"]);
        assert_eq!(heads(true), ["Name", "Who has access"], "the panel open: two columns");
    }

    /// Dark look: the selected row uses Drive's dark selection, not the fixed light one.
    #[test]
    fn selected_row_follows_the_dark_look() {
        let was = theme::photo_dark();
        for dark in [false, true] {
            theme::set_photo_dark(dark);
            assert_eq!(row_fill(true, false), Some(theme::drive_selection()));
            assert_eq!(row_fill(false, true), Some(theme::menu_hover()));
            assert_eq!(row_fill(false, false), None);
        }
        theme::set_photo_dark(true);
        assert_ne!(
            row_fill(true, true),
            Some(crate::theme::rgb(starbase_design::current::house::SELECTED)),
            "the light colour made dark text unreadable"
        );
        theme::set_photo_dark(was);
    }

    #[test]
    fn only_an_active_share_parses() {
        for nothing in [Json::Null, json!({}), json!({ "people": [], "link": "none", "public": false }), json!({ "link": "owner" })] {
            assert_eq!(MyShare::parse(&nothing), None, "{nothing}");
        }
        let s = MyShare::parse(&json!({ "people": [{ "username": "bob", "role": "edit" }], "link": "none", "public": false })).unwrap();
        assert_eq!(s.people, vec![("bob".to_string(), "edit".to_string())]);
        assert!(MyShare::parse(&json!({ "people": [], "link": "view" })).is_some());
        assert!(MyShare::parse(&json!({ "public": true })).is_some());
        let d =
            MyShare::parse(&json!({ "people": [{ "username": "bob", "role": "edit", "since": 1607083200.0 }, { "username": "ann", "role": "view" }],
            "link": "view", "link_since": 1609588800.0, "public": true, "public_since": 1646827200.0, "public_ends": "2026-12-31" }))
            .unwrap();
        assert_eq!((d.since.len(), d.since["bob"], d.link_since), (1, 1607083200.0, Some(1609588800.0)));
        assert_eq!((d.public_since, d.public_ends.as_str()), (Some(1646827200.0), "2026-12-31"));
        let x = MyShare::from_access(&json!({ "people": [{ "username": "bob", "role": "edit", "since": 1607083200.0 }], "link": "none",
            "public": { "on": true, "since": 1646827200.0, "expires": "2026-12-31" } }));
        assert_eq!((x.since["bob"], x.public_since, x.public_ends.as_str()), (1607083200.0, Some(1646827200.0), "2026-12-31"));
    }

    /// Every role for a person and for the link, with and without a public link.
    #[test]
    fn the_summary_says_who_has_it_for_every_choice() {
        let name = |u: &str| if u == "bob" { "Bob".to_string() } else { u.to_string() };
        for (role, words) in [("view", "can view"), ("comment", "can comment"), ("edit", "can change")] {
            let one = MyShare { people: vec![("bob".into(), role.into())], link: "none".into(), public: false, ..Default::default() };
            assert_eq!(one.summary(name), format!("Bob ({words})"));
            let link = MyShare { people: vec![], link: role.into(), public: false, ..Default::default() };
            assert_eq!(link.summary(name), format!("Anyone signed in with the link {words}"));
            let all = MyShare {
                people: vec![("bob".into(), role.into()), ("ann".into(), "view".into())],
                link: role.into(),
                public: true,
                ..Default::default()
            };
            assert_eq!(
                all.summary(name),
                format!("Bob ({words}), ann (can view) · Anyone signed in with the link {words} · Public link (no sign-in needed)")
            );
        }
        let public = MyShare { people: vec![], link: "none".into(), public: true, ..Default::default() };
        assert_eq!(public.summary(name), "Public link (no sign-in needed)");
    }

    #[test]
    fn stop_sharing_takes_everyone_and_both_links_off() {
        let s = MyShare {
            people: vec![("bob".into(), "edit".into()), ("ann".into(), "view".into())],
            link: "edit".into(),
            public: true,
            ..Default::default()
        };
        assert_eq!(
            s.stop_body(),
            json!({ "people": { "bob": "remove", "ann": "remove" }, "everyone": "remove", "link": "none", "public": { "on": false } })
        );
    }
}
