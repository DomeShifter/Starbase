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
}

fn can(role: &str) -> &'static str {
    match role {
        "edit" => "can edit",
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
        };
        (!s.people.is_empty() || s.link != "none" || s.public).then_some(s)
    }

    /// One line saying who has it: "Bob (can edit), Ann (can view) · Anyone signed in with the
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
    pub fn stop_body(&self) -> Json {
        let people: serde_json::Map<String, Json> = self.people.iter().map(|(u, _)| (u.clone(), Json::from("remove"))).collect();
        serde_json::json!({ "people": people, "link": "none", "public": { "on": false } })
    }
}

/// The key a row goes by in the test hook and in its target names: a file's id, a folder's path.
fn key_of(item: &Item) -> &str {
    match item {
        Item::File(k) | Item::Folder(k) => k,
    }
}

impl Home {
    /// The rows of the view, in the order shown: (item, name, its share).
    fn sharing_rows(&self) -> Vec<(Item, String, MyShare)> {
        let (folders, files) = self.contents();
        let folders = folders.into_iter().filter_map(|f| Some((Item::Folder(f.path.clone()), self.folder_label(&f.path), f.sharing?)));
        let files = files.into_iter().filter_map(|f| Some((Item::File(f.id), f.name, f.sharing?)));
        folders.chain(files).collect()
    }

    fn sharing_names(&self, s: &MyShare) -> String {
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
        serde_json::json!({ "rows": rows, "confirm_stop": self.confirm_stop.as_ref().map(key_of) })
    }

    pub(super) fn sharing_ui(&mut self, ui: &mut Ui) {
        house::note(ui, "Your files and folders that other people can open right now.");
        ui.add_space(house::S);
        let rows = self.sharing_rows();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if rows.is_empty() {
                let text = if self.loading {
                    "Loading…"
                } else {
                    "You aren't sharing anything right now. Right-click a file or folder and choose Share… to share it; it then shows here."
                };
                ui.add_space(house::XL);
                ui.label(RichText::new(text).size(house::BODY).color(theme::text_dim()));
            }
            let w = ui.available_width() - 8.0;
            for (item, name, share) in rows.clone() {
                let key = key_of(&item).to_string();
                let (r, resp) = ui.allocate_exact_size(vec2(w, ROW + 6.0), Sense::click());
                house::target(ui.ctx(), &format!("sharing:row:{key}"), r);
                let p = ui.painter().clone();
                if resp.hovered() {
                    p.rect_filled(r, 6, theme::menu_hover());
                }
                let icon_rect = Rect::from_center_size(r.left_center() + vec2(20.0, 0.0), vec2(20.0, 20.0));
                match &item {
                    Item::Folder(path) => {
                        if let Some(f) = self.folder(path).cloned() {
                            folder_icon(ui, &f, icon_rect);
                        }
                    }
                    Item::File(_) => {
                        if let Some(img) = crate::icons::icon(super::items::kind_icon(&name)) {
                            img.paint_at(ui, icon_rect);
                        }
                    }
                }
                // Name over who has it, both cut short with "…" before the buttons.
                let room = (w - 44.0 - 290.0).max(80.0);
                let top = super::items::one_line(&p, name.clone(), 14.0, theme::text(), room);
                p.galley(r.left_center() + vec2(44.0, -8.0 - top.size().y / 2.0), top, theme::text());
                let with = self.sharing_names(&share);
                let sub = super::items::one_line(&p, with.clone(), 12.0, theme::text_dim(), room);
                p.galley(r.left_center() + vec2(44.0, 10.0 - sub.size().y / 2.0), sub, theme::text_dim());
                let resp = resp.on_hover_text(format!("{name}\n{with}"));
                if resp.double_clicked() {
                    self.activate(ui.ctx(), &item);
                }

                let manage = Rect::from_min_size(r.right_top() + vec2(-270.0, 6.0), vec2(96.0, ROW - 6.0));
                let stop = Rect::from_min_size(r.right_top() + vec2(-166.0, 6.0), vec2(160.0, ROW - 6.0));
                house::target(ui.ctx(), &format!("sharing:manage:{key}"), manage);
                house::target(ui.ctx(), &format!("sharing:stop:{key}"), stop);
                #[cfg(target_arch = "wasm32")]
                let folder = matches!(item, Item::Folder(_));
                if ui.put(manage, house::secondary_in("Manage", ACCENT)).on_hover_text("Change who has it").clicked() {
                    self.confirm_stop = None;
                    #[cfg(target_arch = "wasm32")]
                    crate::share::share_item(ui.ctx(), folder, &key, &name);
                }
                if ui.put(stop, egui::Button::new(RichText::new("Stop sharing").color(house::ERROR)).frame(false)).clicked() {
                    self.confirm_stop = Some(item.clone());
                }
            }
        });
        self.stop_sharing_dialog(ui.ctx(), &rows);
    }

    /// The "Stop sharing?" dialog: names who loses access; Cancel keeps the share, the red button ends it.
    fn stop_sharing_dialog(&mut self, ctx: &egui::Context, rows: &[(Item, String, MyShare)]) {
        let Some(item) = self.confirm_stop.clone() else { return };
        let Some((_, name, share)) = rows.iter().find(|r| r.0 == item) else {
            self.confirm_stop = None;
            return;
        };
        let line = format!("{} will lose access to \"{}\". You can share it again later.", self.sharing_names(share), name);
        match house::confirm(ctx, "sharing:confirm", "Stop sharing?", &line, "Stop sharing") {
            starbase_design::ui::Confirm::Open => {}
            starbase_design::ui::Confirm::Cancel => self.confirm_stop = None,
            starbase_design::ui::Confirm::Yes => {
                let folder = matches!(item, Item::Folder(_));
                let key = key_of(&item);
                let url = if folder { format!("api/folders/sharing?path={}", enc(key)) } else { format!("api/files/{key}/sharing") };
                let body = serde_json::to_vec(&share.stop_body()).unwrap_or_default();
                call(&self.store, &self.inbox, ctx, Method::Post, url, Some(body), refresh_after);
                self.confirm_stop = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};
    use serde_json::json;

    /// Opens the Stop sharing dialog for one shared file and presses `button`; returns what is left.
    fn answer(button: &str) -> Home {
        let share = MyShare { people: vec![("bob".into(), "edit".into())], link: "none".into(), public: false };
        let rows = vec![(Item::File("f1".into()), "plan.txt".to_string(), share)];
        let mut home = Home::default();
        home.confirm_stop = Some(Item::File("f1".into()));
        let mut h = Harness::builder()
            .with_size(egui::vec2(700.0, 500.0))
            .build_ui_state(move |ui, home: &mut Home| home.stop_sharing_dialog(ui.ctx(), &rows), home);
        h.run();
        let _ = h.get_by_label("Stop sharing?");
        h.get_by_label(button).click();
        h.run();
        h.run();
        h.into_state()
    }

    #[test]
    fn stop_sharing_asks_in_a_dialog_cancel_keeps_it_the_red_button_goes_ahead() {
        assert!(answer("Cancel").confirm_stop.is_none(), "Cancel closes the dialog");
        assert!(answer("Stop sharing").confirm_stop.is_none(), "the red button answers it");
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
    }

    /// Every role for a person and for the link, with and without a public link.
    #[test]
    fn the_summary_says_who_has_it_for_every_choice() {
        let name = |u: &str| if u == "bob" { "Bob".to_string() } else { u.to_string() };
        for (role, words) in [("view", "can view"), ("comment", "can comment"), ("edit", "can edit")] {
            let one = MyShare { people: vec![("bob".into(), role.into())], link: "none".into(), public: false };
            assert_eq!(one.summary(name), format!("Bob ({words})"));
            let link = MyShare { people: vec![], link: role.into(), public: false };
            assert_eq!(link.summary(name), format!("Anyone signed in with the link {words}"));
            let all = MyShare { people: vec![("bob".into(), role.into()), ("ann".into(), "view".into())], link: role.into(), public: true };
            assert_eq!(
                all.summary(name),
                format!("Bob ({words}), ann (can view) · Anyone signed in with the link {words} · Public link (no sign-in needed)")
            );
        }
        let public = MyShare { people: vec![], link: "none".into(), public: true };
        assert_eq!(public.summary(name), "Public link (no sign-in needed)");
    }

    #[test]
    fn stop_sharing_takes_everyone_and_both_links_off() {
        let s = MyShare { people: vec![("bob".into(), "edit".into()), ("ann".into(), "view".into())], link: "edit".into(), public: true };
        assert_eq!(s.stop_body(), json!({ "people": { "bob": "remove", "ann": "remove" }, "link": "none", "public": { "on": false } }));
    }
}
