//! Details › Versions: Drive's "Manage versions" for any file, drawn with the same rows as the
//! editors' Version history panel (`starbase_design::ui::version_history`, card 151). Reading the
//! server's list, the dates, the requests and the Name/Restore rules are the shared
//! `starbase_design::ui::version_client` (card 163), the same in every app. The server keeps the
//! earlier versions of every file (`api/files/<id>/history`); people who can view the file see the
//! list too, only people who can change it restore or name (`can_restore` comes from the server,
//! never guessed). Drive extras: "Upload new version…" and "Download" for the picked version, and
//! each row's size. A restore is a new version; the server keeps a "Before restore" one first.

use eframe::egui::{self, RichText};
use starbase_design::ui::version_client::{CURRENT, Client, Req};
use starbase_design::ui::version_history::{self as vh, Action, VersionRow};

use crate::{house, theme};

/// What a click in Details › Versions asks for.
#[derive(Debug, PartialEq)]
pub(super) enum Act {
    /// Something the shared client asks for (load more, restore, name, retry).
    Ask(Req),
    /// Download this earlier version (the server's version id).
    Download(String),
    Upload,
}

/// A fresh client for a file's versions, with Drive's panel switches.
pub(super) fn new_client() -> Client {
    let mut c = Client::default();
    c.open = true;
    c.panel.open = true;
    // Drive has no side-by-side view of a version, and a copy is a Download here.
    c.panel.can_compare = false;
    c.panel.can_copy = false;
    c.panel.can_download = true;
    // Upload / Download sit on the shared panel's one action row, shown only when usable.
    c.panel.can_upload = true;
    c
}

/// The list as panel rows: the shared rows, with how big each version is where the editors show
/// what changed.
pub(super) fn version_rows(c: &Client) -> Vec<VersionRow> {
    c.list
        .iter()
        .flatten()
        .enumerate()
        .map(|(i, v)| {
            let mut r = v.row(i as u64);
            let size = super::size_text(v.size);
            r.summary = Some(r.summary.map_or(size.clone(), |s| format!("{s} · {size}")));
            r
        })
        .collect()
}

/// The rows as shown ("16:40 · ann · Current version"), for the test hook.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn rows(c: &Client) -> Vec<String> {
    version_rows(c).iter().map(|r| format!("{} · {}", r.first_line(), r.second_line())).collect()
}

/// Details › Versions. `client` is None while loading; its panel state is refreshed from each
/// answer.
pub(super) fn ui(ui: &mut egui::Ui, client: Option<&mut Client>) -> Vec<Act> {
    let Some(c) = client else {
        ui.label(RichText::new("Loading…").size(house::BODY).color(theme::look().dim));
        return Vec::new();
    };
    ui.add_space(house::S);
    let look = theme::look();
    let rows = version_rows(c);
    let out = ui.allocate_ui(egui::vec2(ui.available_width(), 340.0), |ui| vh::version_list(ui, look, &rows, &mut c.panel)).inner;
    for (name, r) in &out.targets {
        house::target(ui.ctx(), name, *r);
    }
    let mut acts = Vec::new();
    let mut shared = Vec::new();
    for a in out.actions {
        match a {
            Action::Download(v) => acts.extend(c.id_of(v).filter(|id| id != CURRENT).map(Act::Download)),
            Action::Upload if c.panel.can_restore => acts.push(Act::Upload),
            a => shared.push(a),
        }
    }
    c.act(shared);
    // Drive shows no preview of a version, so a pick or a close asks for nothing here.
    acts.extend(c.take_reqs().into_iter().filter(|r| !matches!(r, Req::Show(_) | Req::Close | Req::Copy(_))).map(Act::Ask));
    acts
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use starbase_design::ui::version_client::Listing;
    use starbase_design::ui::version_history::Mark;

    fn client(can_restore: bool) -> Client {
        // 2026-11-30 16:40 UTC, then a named version and a "before restore" one.
        let mut c = new_client();
        let l = Listing::parse(&json!({
            "can_restore": can_restore, "more": false,
            "current": { "author": "ann", "saved": 1_796_056_800, "size": 3 },
            "versions": [
                { "v": "20261130T0640", "author": "boss", "saved": 1_796_020_800, "size": 3, "name": "Final draft", "auto": "" },
                { "v": "20261129T1200", "author": "", "saved": 1_795_953_600, "size": 2048, "name": "", "auto": "before-restore" },
            ]
        }));
        c.loaded(Ok(l), false);
        c
    }

    fn draw(c: &mut Client) -> Vec<Act> {
        let ctx = egui::Context::default();
        let mut acts = Vec::new();
        ctx.run_ui(egui::RawInput::default(), |u| acts = ui(u, Some(c))).textures_delta.clear();
        acts
    }

    #[test]
    fn rows_from_the_server_list() {
        let rows = version_rows(&client(true));
        assert_eq!(
            rows.iter().map(|r| r.mark).collect::<Vec<_>>(),
            vec![Mark::Current, Mark::Named, Mark::BeforeRestore],
            "a named version shows as named"
        );
        assert_eq!(rows[1].second_line(), "Final draft");
        assert_eq!(rows[1].summary.as_deref(), Some("3 B"));
        assert_eq!(rows[2].who, "Someone");
        assert_eq!(rows[2].second_line(), "Before restore");
        assert_eq!(rows[2].summary.as_deref(), Some("2 KB"));
        assert_eq!(rows[0].first_line(), "16:40 · ann");
    }

    #[test]
    fn drive_menu_has_no_compare_or_copy() {
        let c = client(true);
        assert!(c.panel.open && !c.panel.can_compare && !c.panel.can_copy);
        assert_eq!(vh::menu_items(&c.panel, false), vec!["Name this version", "Download", "Restore"]);
        assert_eq!(vh::menu_items(&c.panel, true), vec!["Name this version"]);
    }

    #[test]
    fn viewers_see_the_list_but_cannot_restore() {
        let mut c = client(false);
        draw(&mut c);
        assert!(!c.panel.can_restore);
        assert_eq!(vh::menu_items(&c.panel, false), vec!["Download"], "viewer menu offers Download on an older version");
        assert!(vh::menu_items(&c.panel, true).is_empty());
        assert!(client(true).panel.can_restore);
    }

    #[test]
    fn error_answer_shows_the_error_state() {
        let mut c = new_client();
        c.loaded(Err("offline".into()), false);
        draw(&mut c);
        assert!(c.panel.error);
    }
}
