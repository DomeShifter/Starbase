//! Settings > Folders > Server folders (card 118): ONE row per folder the server was given, with
//! the faces of who has it and Share… (the shared people picker) or, for a missing folder,
//! Remove (asked first; off every account, with Undo). Also the section jump bar pinned under the tabs.
//! Kept out of account.rs so the row logic is testable on its own.

use egui::{Align, Align2, FontId, Layout, Rect, RichText, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use serde_json::{Value as Json, json};
use starbase_design::ui::people_picker::{Access, PickPerson};

use crate::house;

/// Row height: two lines of words.
const ROW_H: f32 = 56.0;
/// Leading icon column.
const LEAD: f32 = 52.0;
/// One face and how far apart faces sit (they overlap).
const FACE: f32 = 26.0;
const FACE_STEP: f32 = 22.0;

use house::c;

/// One server folder as the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct ServerRow {
    pub path: String,
    pub name: String,
    pub mounted: bool,
    pub network: bool,
    /// Who has it, with their access, in the server's order.
    pub people: Vec<(String, Access)>,
}

impl ServerRow {
    pub fn detail(&self) -> String {
        if !self.mounted {
            return "Missing. Put it back, or remove it.".into();
        }
        let base = if self.network { "Network drive, not in backups" } else { "In backups" };
        if self.people.is_empty() { format!("{base} \u{b7} not given to anyone yet") } else { base.into() }
    }
}

/// The rows from `GET api/server-folders` (`folders`): one per folder, never one per person.
pub fn rows(v: &Json) -> Vec<ServerRow> {
    let strs = |x: &Json| x.as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_string)).collect::<Vec<_>>();
    let mut out: Vec<ServerRow> = v["folders"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            let mut given = strs(&f["accounts"]);
            // An older single-account record: "given" with no list means its own account.
            if given.is_empty() && f["given"].as_bool() == Some(true) {
                given.push(f["account"].as_str().unwrap_or_default().to_string());
            }
            let viewers = strs(&f["viewers"]);
            ServerRow {
                path: f["path"].as_str().unwrap_or_default().into(),
                name: f["name"].as_str().unwrap_or_default().into(),
                mounted: f["mounted"].as_bool() != Some(false),
                network: f["network"].as_bool() == Some(true),
                people: given
                    .into_iter()
                    .map(|u| {
                        let a = if viewers.contains(&u) { Access::View } else { Access::Change };
                        (u, a)
                    })
                    .collect(),
            }
        })
        .collect();
    // Missing folders last (stable: the server's order is kept inside each group).
    out.sort_by_key(|r| !r.mounted);
    out
}

/// One request to `api/server-folders`: give (POST "to", with access) or take off (DELETE "from").
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub give: bool,
    pub path: String,
    pub who: String,
    pub access: &'static str,
    /// The row said Missing: the server refuses when the folder is back (card 447).
    pub missing: bool,
}

impl Call {
    pub fn body(&self) -> Json {
        let mut b = json!({"path": self.path, "access": self.access});
        b[if self.give { "to" } else { "from" }] = json!(self.who);
        if self.missing {
            b["missing"] = json!(true);
        }
        b
    }
}

/// Remove for a missing folder: take it off EVERY account (James may change this to "only the
/// owner's": this is the one place). Returns the calls and the Undo calls that give it back with
/// each person's access as it was.
pub fn remove_all(row: &ServerRow) -> (Vec<Call>, Vec<Call>) {
    let off = row.people.iter().map(|(u, _)| Call { give: false, path: row.path.clone(), who: u.clone(), access: "change", missing: true }).collect();
    let back =
        row.people.iter().map(|(u, a)| Call { give: true, path: row.path.clone(), who: u.clone(), access: a.word(), missing: false }).collect();
    (off, back)
}

/// The calls the picker's Done makes.
pub fn share_calls(path: &str, changes: &[(String, Option<Access>)]) -> Vec<Call> {
    let call = |(u, a): &(String, Option<Access>)| Call {
        give: a.is_some(),
        path: path.into(),
        who: u.clone(),
        access: a.map_or("change", Access::word),
        missing: false,
    };
    changes.iter().map(call).collect()
}

/// How many faces show before "+N": 3, or 2 in a narrow window (640).
pub fn faces_fit(width: f32) -> usize {
    if width < 760.0 { 2 } else { 3 }
}

/// What a click in the list asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum RowAct {
    Share(String),
    /// Remove on a missing folder: the row asks first.
    AskRemove(String),
    KeepIt,
    RemoveAll(String),
}

/// Who the faces are: username → (shown name, saved colour).
pub type Faces<'a> = &'a dyn Fn(&str) -> (String, String);

/// The Server folders list card. Targets: `settings:folders:server:row:<path>` (row),
/// `…:share` / `…:remove` (button), `…:faces`; the card `settings:folders:server:list`.
/// `asking`: the missing folder whose row is the question now (`…:confirm`, `…:cancel`).
pub fn list_ui(ui: &mut Ui, rows: &[ServerRow], who: Faces, enabled: bool, asking: Option<&str>) -> Option<RowAct> {
    let mut act = None;
    if rows.is_empty() {
        empty_ui(ui);
        return None;
    }
    let fit = faces_fit(ui.ctx().content_rect().width());
    house::list(ui, "settings:folders:server:list", |ui| {
        for (i, row) in rows.iter().enumerate() {
            // Only while it is missing: back meanwhile, the row is an ordinary one again.
            let asked = !row.mounted && asking == Some(row.path.as_str());
            let a = if asked { remove_question(ui, row, enabled) } else { row_ui(ui, row, i > 0, fit, who, enabled) };
            act = a.or(act.take());
        }
    });
    ui.add_space(house::M);
    ui.label(RichText::new("Hover over the faces to see names and access (Can change or Can view).").size(house::NOTE).weak());
    act
}

/// The row of a missing folder after Remove: what goes, and what Undo can't bring back.
fn remove_question(ui: &mut Ui, row: &ServerRow, enabled: bool) -> Option<RowAct> {
    let t = format!("settings:folders:server:row:{}", row.path);
    let question = format!("Remove \u{201c}{}\u{201d} from everyone?", row.name);
    let line =
        "Everything shared from it stops being shared, and its public links end. Undo doesn't bring those back. The files stay where they are.";
    let answer = ui.add_enabled_ui(enabled, |ui| house::confirm_inline(ui, &t, &question, line, "Remove")).inner;
    answer.map(|yes| if yes { RowAct::RemoveAll(row.path.clone()) } else { RowAct::KeepIt })
}

fn empty_ui(ui: &mut Ui) {
    let p = house::palette();
    house::list(ui, "settings:folders:server:list", |ui| {
        ui.add_space(house::XL);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("The server wasn't given any folders").size(house::BODY).color(c(p.text)));
            ui.add_space(house::XS);
            ui.label(RichText::new("Folders added in the server's setup file show here, ready to share.").size(house::NOTE).color(c(p.muted)));
        });
        ui.add_space(house::XL);
    });
}

fn row_ui(ui: &mut Ui, row: &ServerRow, divider: bool, fit: usize, who: Faces, enabled: bool) -> Option<RowAct> {
    let p = house::palette();
    let t = format!("settings:folders:server:row:{}", row.path);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    // Dividers only between folders: a line above every row but the first.
    if divider {
        ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, c(p.line)));
    }
    house::target(ui.ctx(), &t, rect);
    let icon_ink = if row.mounted { c(p.muted) } else { c(p.error) };
    house::paint_icon(ui, "folder", "\u{25aa}", Rect::from_min_size(rect.min, vec2(LEAD, ROW_H)), icon_ink);
    // Right side, right to left: the button, then the faces (or "No one yet").
    let inner = Rect::from_min_max(pos2(rect.left() + LEAD, rect.top()), pos2(rect.right() - house::L, rect.bottom()));
    let mut right = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)));
    right.spacing_mut().item_spacing.x = house::L;
    let nobody = row.people.is_empty();
    let (label, kind) = if !row.mounted { ("Remove", "remove") } else { ("Share\u{2026}", "share") };
    let pill = if nobody && row.mounted { house::primary(label) } else { house::secondary(label) };
    let b = right.add_enabled(enabled, pill);
    house::target(ui.ctx(), &format!("{t}:{kind}"), b.rect);
    let clicked = b.clicked().then(|| if row.mounted { RowAct::Share(row.path.clone()) } else { RowAct::AskRemove(row.path.clone()) });
    let faces_left = if nobody {
        let r = right.label(RichText::new("No one yet").size(house::NOTE).color(c(p.text)));
        house::target(ui.ctx(), &format!("{t}:faces"), r.rect);
        r.rect.left()
    } else {
        faces_ui(&mut right, &t, row, fit, who)
    };
    // Words: name and second line, centred as a block (same height and baseline on every row).
    let words = Rect::from_min_max(inner.min, pos2((faces_left - house::S).max(inner.left()), inner.bottom()));
    let mut w = ui.new_child(UiBuilder::new().max_rect(words).layout(Layout::top_down(Align::Min)));
    w.spacing_mut().item_spacing.y = 2.0;
    let line = |s: f32| w.fonts_mut(|f| f.row_height(&FontId::proportional(s)));
    let used = line(house::BODY) + 2.0 + line(house::NOTE);
    w.add_space(((ROW_H - used) / 2.0).max(0.0));
    w.add(egui::Label::new(RichText::new(&row.name).size(house::BODY).color(c(p.text))).truncate());
    let ink = if row.mounted { c(p.muted) } else { c(p.error) };
    let d = w.add(egui::Label::new(RichText::new(row.detail()).size(house::NOTE).color(ink)).truncate());
    house::target(ui.ctx(), &format!("{t}:detail"), d.rect);
    clicked
}

/// Overlapping faces, at most `fit` then "+N"; hovering lists everyone with their access.
fn faces_ui(ui: &mut Ui, t: &str, row: &ServerRow, fit: usize, who: Faces) -> f32 {
    let p = house::palette();
    let shown = row.people.len().min(fit);
    let more = row.people.len() - shown;
    let chip_w = if more > 0 { 36.0 } else { 0.0 };
    let w = FACE + FACE_STEP * (shown.saturating_sub(1)) as f32 + if more > 0 { house::S + chip_w } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, FACE), Sense::hover());
    let painter = ui.painter();
    for (i, (u, _)) in row.people.iter().take(shown).enumerate() {
        let (name, colour) = who(u);
        let centre = pos2(rect.left() + FACE / 2.0 + FACE_STEP * i as f32, rect.center().y);
        let fill = starbase_design::people::fill(&colour, &name);
        painter.circle(centre, FACE / 2.0, c(fill), Stroke::new(2.0, c(p.chrome)));
        let ink = c(starbase_design::people::INITIALS);
        painter.text(centre, Align2::CENTER_CENTER, starbase_design::people::initial(&name), FontId::proportional(FACE * 0.5), ink);
    }
    if more > 0 {
        let chip = Rect::from_min_size(pos2(rect.right() - chip_w, rect.top()), vec2(chip_w, FACE));
        painter.rect_filled(chip, FACE / 2.0, c(p.pill));
        painter.text(chip.center(), Align2::CENTER_CENTER, format!("+{more}"), FontId::proportional(house::NOTE), c(p.text));
    }
    house::target(ui.ctx(), &format!("{t}:faces"), rect);
    let tip = row.people.iter().map(|(u, a)| format!("{}: {}", who(u).0, a.label())).collect::<Vec<_>>().join("\n");
    resp.on_hover_text(tip);
    rect.left()
}

/// The section jump bar, pinned under the tabs (card 118): one pill per section with the
/// current one highlighted, "Back to top" at the right only once scrolled. Returns the section
/// to jump to (`Some(None)` = back to top). Targets `settings:folders:jump:<i>`, `settings:folders:top`.
pub fn jump_bar(ui: &mut Ui, rect: Rect, sections: &[&str], current: usize, scrolled: bool) -> Option<Option<usize>> {
    let p = house::palette();
    let mut out = None;
    ui.painter().rect_filled(rect, 0.0, ui.visuals().window_fill());
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, c(p.line)));
    ui.scope_builder(UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = house::XS;
        for (i, name) in sections.iter().enumerate() {
            let on = i == current;
            let ink = if on { c(p.sel_text) } else { c(p.text) };
            ui.visuals_mut().selection.bg_fill = c(p.sel);
            ui.visuals_mut().selection.stroke.color = c(p.sel_text);
            let r = ui.selectable_label(on, RichText::new(*name).size(house::BODY).color(ink));
            house::target(ui.ctx(), &format!("settings:folders:jump:{i}"), r.rect);
            if r.clicked() {
                out = Some(Some(i));
            }
        }
        if scrolled {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let r = ui.add(house::link("Back to top"));
                house::target(ui.ctx(), "settings:folders:top", r.rect);
                if r.clicked() {
                    out = Some(None);
                }
            });
        }
    });
    house::target(ui.ctx(), "settings:folders:strip", rect);
    out
}

/// The picker's people: every account (the signed-in one marked), from (username, name, colour, owner).
pub fn pick_people(all: &[(String, String, String, bool)], me: &str) -> Vec<PickPerson> {
    all.iter()
        .map(|(u, n, col, owner)| PickPerson { username: u.clone(), name: n.clone(), colour: col.clone(), you: u == me, owner: *owner })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn server() -> Json {
        json!({"folders": [
            {"path": "dump", "name": "Fedora Desktop Dump", "accounts": ["james", "aurelie", "claude"], "viewers": ["claude"]},
            {"path": "media", "name": "Media", "network": true, "accounts": ["james", "aurelie", "claude", "dana", "jo"]},
            {"path": "study", "name": "Study", "accounts": ["aurelie"]},
            {"path": "old", "name": "Old Phone Backup", "mounted": false, "accounts": ["james", "jo"], "viewers": ["jo"]},
            {"path": "scans", "name": "Scans", "accounts": []},
        ]})
    }

    fn names(u: &str) -> (String, String) {
        (u.to_string(), String::new())
    }

    #[test]
    fn one_row_per_folder_not_per_person() {
        let r = rows(&server());
        assert_eq!(r.len(), 5);
        assert_eq!(r[0].people, vec![("james".into(), Access::Change), ("aurelie".into(), Access::Change), ("claude".into(), Access::View)]);
        assert_eq!(r[1].detail(), "Network drive, not in backups");
        assert_eq!(r[3].detail(), "In backups \u{b7} not given to anyone yet");
        assert_eq!(r[4].detail(), "Missing. Put it back, or remove it.");
        // Drawn: one row per folder, one button each (Share… or Remove), no "Add to" rows.
        let r2 = r.clone();
        let mut h = Harness::builder().with_size(vec2(1280.0, 720.0)).build_ui(move |ui| {
            list_ui(ui, &r2, &names, true, None);
        });
        h.run();
        assert_eq!(h.query_all_by_label("Share\u{2026}").count(), 4);
        assert_eq!(h.query_all_by_label("Remove").count(), 1);
        assert!(h.query_by_label_contains("Add to").is_none());
        assert!(h.query_by_label("No one yet").is_some());
    }

    #[test]
    fn faces_three_wide_two_narrow() {
        assert_eq!(faces_fit(1280.0), 3);
        assert_eq!(faces_fit(640.0), 2);
    }

    #[test]
    fn remove_all_then_undo_gives_each_person_back_their_access() {
        let r = rows(&server());
        let (off, back) = remove_all(&r[4]);
        assert_eq!(off.len(), 2);
        assert!(off.iter().all(|c| !c.give && c.path == "old"));
        assert_eq!(
            off[0].body(),
            json!({"path": "old", "from": "james", "access": "change", "missing": true}),
            "the server is told the row said Missing"
        );
        assert_eq!(back.iter().map(|c| (c.who.as_str(), c.access)).collect::<Vec<_>>(), [("james", "change"), ("jo", "view")]);
        assert_eq!(back[1].body(), json!({"path": "old", "to": "jo", "access": "view"}));
    }

    type Asking = (Vec<ServerRow>, Option<String>, Vec<RowAct>);

    /// The list as Settings shows it: the first Remove makes the row ask.
    fn asking_list() -> Harness<'static, Asking> {
        let mut h = Harness::builder().with_size(vec2(1280.0, 720.0)).build_ui_state(
            |ui, (rows, asking, acts): &mut Asking| match list_ui(ui, rows, &names, true, asking.as_deref()) {
                Some(RowAct::AskRemove(path)) => *asking = Some(path),
                Some(RowAct::KeepIt) => *asking = None,
                Some(a) => acts.push(a),
                None => {}
            },
            (rows(&server()), None, Vec::new()),
        );
        h.run();
        h.get_by_label("Remove").click();
        h.run();
        h
    }

    /// Card 447: Remove asks first and says what ends; Cancel leaves everything.
    #[test]
    fn remove_on_a_missing_folder_asks_first() {
        let mut h = asking_list();
        assert!(h.state().2.is_empty(), "nothing is removed by the first click");
        assert!(h.query_by_label("Remove \u{201c}Old Phone Backup\u{201d} from everyone?").is_some());
        assert!(h.query_by_label_contains("its public links end").is_some());
        h.get_by_label("Cancel").click();
        h.run();
        assert!(h.state().2.is_empty());
        assert!(h.query_by_label_contains("from everyone?").is_none());
        let mut h = asking_list();
        h.get_by_label("Remove").click();
        h.run();
        assert_eq!(h.state().2, [RowAct::RemoveAll("old".into())]);
    }

    /// The list is read again while the row asks, and the folder is back: the question goes.
    #[test]
    fn the_question_goes_when_the_folder_is_back() {
        let mut h = asking_list();
        h.state_mut().0.iter_mut().for_each(|r| r.mounted = true);
        h.run();
        assert!(h.query_by_label_contains("from everyone?").is_none());
        assert!(h.query_by_label("Remove").is_none());
    }

    #[test]
    fn share_calls_give_change_and_take_off() {
        let ch = vec![("bea".to_string(), Some(Access::View)), ("jo".to_string(), None)];
        let calls = share_calls("media", &ch);
        assert_eq!(calls[0].body(), json!({"path": "media", "to": "bea", "access": "view"}));
        assert_eq!(calls[1].body(), json!({"path": "media", "from": "jo", "access": "change"}));
    }

    #[test]
    fn empty_server_says_so() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 720.0)).build_ui(|ui| {
            list_ui(ui, &[], &names, true, None);
        });
        h.run();
        assert!(h.query_by_label("The server wasn't given any folders").is_some());
    }
}
