//! Slides' Share window tests that run on the desktop (the wrapper in share.rs is wasm-only). What
//! the window reads and sends is shared by every app: `starbase_design::ui::share_wire` (card 355).

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use serde_json::json;
    use starbase_design::Role;
    use starbase_design::ui::Look;
    use starbase_design::ui::share_dialog::SharePerson;
    use starbase_design::ui::share_dialog::{Kind, ShareDialog, ShareOut};
    use starbase_design::ui::share_wire::share_person;

    fn p(u: &str, role: Option<Role>) -> SharePerson {
        let mut name = u.to_string();
        name[..1].make_ascii_uppercase();
        SharePerson { username: u.into(), name, colour: String::new(), role, you: u == "james" }
    }

    /// A presentation: James owns it, Aurelie edits, Claude views, Sam has no access.
    fn deck(you: Role, link: Option<Role>) -> ShareDialog {
        let mut d = ShareDialog::new(Kind::Slides, "Quarterly review.pptx");
        let with = vec![p("james", Some(Role::Owner)), p("aurelie", Some(Role::Editor)), p("claude", Some(Role::Viewer))];
        let all = ["james", "aurelie", "claude", "sam"].iter().map(|u| p(u, None)).collect();
        d.load(with, all, link, you);
        d
    }

    fn harness(d: ShareDialog) -> Harness<'static, (ShareDialog, ShareOut)> {
        let mut h = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
            |ui, st: &mut (ShareDialog, ShareOut)| {
                let ctx = ui.ctx().clone();
                st.1 = st.0.show(&ctx, &Look::LIGHT, "t");
            },
            (d, ShareOut::default()),
        );
        h.run();
        h
    }

    #[test]
    fn slides_offers_the_roles_and_link_options_it_always_had() {
        let d = deck(Role::Owner, None);
        let roles: Vec<&str> = d.kind.roles().iter().map(|r| d.kind.word(Some(*r))).collect();
        assert_eq!(roles, ["view", "comment", "edit"], "Viewer, Commenter, Editor as before");
        let menu: Vec<&str> = d.choices("claude").iter().map(|c| d.kind.word(*c)).collect();
        assert_eq!(menu, ["view", "comment", "edit", "remove"], "a person's menu ends with Remove access");
        let general: Vec<&str> = d.link_choices().iter().map(|l| starbase_design::ui::share_dialog::link_word(*l)).collect();
        assert_eq!(general, ["none", "view", "comment", "edit"], "restricted, or anyone here can view, comment, edit");
        assert_eq!(d.name, "Quarterly review.pptx");
        assert_eq!(ShareDialog::new(Kind::Slides, "").name, "Untitled presentation", "the name Slides always showed");
    }

    #[test]
    fn the_owner_sees_the_share_controls_in_the_shared_window() {
        let h = harness(deck(Role::Owner, Some(Role::Viewer)));
        assert!(h.query_by_label("Access for Claude").is_some(), "role menu for Claude");
        let out = &h.state().1;
        assert!(out.general.is_some() && out.copy.is_some(), "General access and Copy link");
        assert_eq!(out.buttons.len(), 2, "Cancel and Done");
    }

    #[test]
    fn a_viewer_sees_no_share_controls() {
        let h = harness(deck(Role::Viewer, None));
        let d = &h.state().0;
        assert!(d.choices("sam").is_empty() && d.link_choices().iter().all(|l| l.is_none()), "nothing to pick");
        assert!(!d.may_edit("claude") && !d.may_edit("aurelie"));
        assert!(h.query_by_label("Access for Claude").is_none() && h.query_by_label("Access for Aurelie").is_none(), "no role menus");
        assert!(h.state().1.general_options.is_empty(), "no General access choices");
    }

    #[test]
    fn picking_and_done_send_the_words_the_server_has_always_taken() {
        let mut d = deck(Role::Owner, None);
        d.set("claude", Some(Role::Commenter));
        d.add("sam");
        d.link = Some(Role::Editor);
        let b = d.changes().and_then(|e| e.to_body(None, false)).unwrap_or(json!(null));
        assert_eq!(b["people"]["claude"], "comment");
        assert_eq!(b["people"]["sam"], "view", "a new person starts at Can view (Add as)");
        assert_eq!(b["link"], "edit");
        assert!(b["people"].get("james").is_none(), "the owner is never sent");
    }

    #[test]
    fn server_accounts_read_as_before() {
        let v = json!({"username": "ada", "name": "Ada", "colour": "#336699", "role": "comment"});
        let a = share_person(&v, "ada");
        assert_eq!((a.username.as_str(), a.role, a.you), ("ada", Some(Role::Commenter), true));
        assert_eq!(share_person(&json!({"username": "bo", "role": null}), "ada").role, None);
    }
}
