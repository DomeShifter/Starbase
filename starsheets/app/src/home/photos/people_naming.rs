//! Naming a People entry in place (card 182 step 3, frames 5.1-5.3). The box opens with the old
//! name selected, so typing replaces it. Typing lists this account's people whose name matches
//! (exact first, then names that start with it: the shared `match_order`), each with its face,
//! "N pictures" and an accent **Merge** tag, then **New person "…"** last; the list opens above
//! the box when there is no room below. Enter takes the highlighted row (the first by default).
//!
//! Picking a person, or saving a name someone already has (Enter, or clicking away), asks
//! **"Sam already exists"**: **Merge** joins these pictures into Sam (the shared merge call and
//! Undo bar from `people_merge.rs`); **Keep separate** saves the name, so there are two Sams.
use egui::{Pos2, Rect, Ui, vec2};
#[cfg(any(test, target_arch = "wasm32"))]
use serde_json::Value as Json;
use serde_json::json;
use starbase_design::half_written::WindowField;
use starbase_design::ui::{SuggestRow, line_field_at, match_order, suggest_keys, suggest_list};

use super::super::PhotoMode;
use super::super::albums::Card;
use super::{merge, name_commit, pictures};
use crate::house;
use crate::store::Backend;
use crate::theme;

/// A row of the naming list.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum NameRow {
    /// An existing person (their id): picking it asks to merge.
    Person(String),
    /// `New person "…"`: saves what was typed.
    New(String),
}

/// What finishing the name box does.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum NameAct {
    Nothing,
    Save(String),
    /// Ask "… already exists" about this person (their id).
    Ask(String),
}

/// The "already exists" question: `from` (the entry being named) would join `into`; `typed` is
/// what Keep separate saves.
#[derive(Clone, Debug)]
pub(super) struct Exists {
    pub from: Card,
    pub into: Card,
    pub typed: String,
}

/// The naming list for `typed` while naming the entry `self_id`: matching named people (never
/// itself), exact first then prefix, then New person last. Nothing typed, no list.
pub(super) fn name_rows(named: &[Card], self_id: &str, typed: &str) -> Vec<NameRow> {
    let t = typed.trim();
    if t.is_empty() {
        return Vec::new();
    }
    let others: Vec<&Card> = named.iter().filter(|c| c.id != self_id && !c.name.trim().is_empty()).collect();
    let mut rows: Vec<NameRow> =
        match_order(others.iter().map(|c| c.name.as_str()), t).into_iter().map(|i| NameRow::Person(others[i].id.clone())).collect();
    rows.push(NameRow::New(t.to_string()));
    rows
}

/// The list row's label: the person's name, or `New person "Sa"`.
pub(super) fn row_label(named: &[Card], row: &NameRow) -> String {
    match row {
        NameRow::Person(id) => named.iter().find(|c| &c.id == id).map_or_else(String::new, |c| c.name.clone()),
        NameRow::New(t) => format!("New person \u{201c}{t}\u{201d}"),
    }
}

/// What finishing with the typed name does: nothing (Esc, empty, unchanged), ask when another
/// person already has that name (any case), else save it.
pub(super) fn name_decision(esc: bool, typed: &str, old: &str, named: &[Card], self_id: &str) -> NameAct {
    let Some(t) = name_commit(esc, typed, old) else { return NameAct::Nothing };
    let low = t.to_lowercase();
    match named.iter().find(|c| c.id != self_id && c.name.trim().to_lowercase() == low) {
        Some(c) => NameAct::Ask(c.id.clone()),
        None => NameAct::Save(t),
    }
}

/// What picking a row does.
pub(super) fn row_act(row: &NameRow, old: &str) -> NameAct {
    match row {
        NameRow::Person(id) => NameAct::Ask(id.clone()),
        NameRow::New(t) => name_commit(false, t, old).map_or(NameAct::Nothing, NameAct::Save),
    }
}

/// The question's title and words: "Sam already exists", "Join these 14 pictures into Sam? You
/// can undo this."
pub(super) fn exists_words(from: &Card, into: &Card) -> (String, String) {
    let these = if from.count == 1 { "this picture".to_string() } else { format!("these {}", pictures(from.count)) };
    (format!("{} already exists", into.name), format!("Join {these} into {}? You can undo this.", into.name))
}

impl PhotoMode {
    /// The name box typed in place, for the card on the People list (`at`) or the person page's
    /// title (`at` None: laid out in the row, title size), with its naming list.
    pub(super) fn name_box(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, c: &Card, at: Option<Rect>, targets: &[&str]) {
        let size = if at.is_some() { house::BODY } else { house::TITLE };
        // On a card the box takes the tile's whole width (the name line plus the card's side
        // padding) and grows only into the padding above and below it: the grid never moves
        // while a name is typed (card 198).
        let at = at.map(|r| r.expand2(vec2(house::M, house::XS)));
        let id = egui::Id::unique(("people-name-box", c.id.as_str()));
        // Enter and the arrows are taken before the box sees them (Enter must not end the edit),
        // but the list they act on is rebuilt below from this frame's typing: the last letter and
        // Enter can arrive in one frame ("Twelve" saved as "Twelv" otherwise).
        let had_focus = ctx.memory(|m| m.has_focus(id));
        let n = name_rows(&self.alb.ppl.named, &c.id, &self.alb.ppl.text).len();
        let enter = had_focus && suggest_keys(ui, n, &mut self.alb.ppl.pick, false);
        let before = self.alb.ppl.text.clone();
        let text = &mut self.alb.ppl.text;
        let t = match at {
            Some(r) => line_field_at(ui, theme::look(), r, &mut WindowField(text), id, size, "Name"),
            None => ui.add(
                starbase_design::half_written::edit_line(&mut WindowField(text))
                    .id(id)
                    .hint_text("Name")
                    .desired_width(280.0)
                    .font(egui::FontId::proportional(size)),
            ),
        };
        if self.alb.ppl.text != before {
            self.alb.ppl.pick = 0;
        }
        let rows = name_rows(&self.alb.ppl.named, &c.id, &self.alb.ppl.text);
        for name in targets {
            house::target(ctx, name, t.rect);
        }
        if std::mem::take(&mut self.alb.ppl.focus) {
            // Rename selects the old name: typing replaces it.
            t.request_focus();
            let mut s = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(self.alb.ppl.text.chars().count()));
            s.cursor.set_char_range(Some(all));
            s.store(ctx, id);
            return;
        }
        let mut act = None;
        if !rows.is_empty() && (had_focus || t.has_focus()) {
            let views: Vec<SuggestRow> = rows
                .iter()
                .map(|r| {
                    let person = match r {
                        NameRow::Person(id) => self.alb.ppl.named.iter().find(|c| &c.id == id),
                        NameRow::New(_) => None,
                    };
                    SuggestRow {
                        label: row_label(&self.alb.ppl.named, r),
                        detail: person.map(|p| pictures(p.count)),
                        tag: person.map(|_| "Merge".to_string()),
                        lead: true,
                        ..Default::default()
                    }
                })
                .collect();
            let faces: Vec<Option<Card>> = rows
                .iter()
                .map(|r| match r {
                    NameRow::Person(id) => self.alb.ppl.named.iter().find(|c| &c.id == id).cloned(),
                    NameRow::New(_) => None,
                })
                .collect();
            let pick = self.alb.ppl.pick.min(rows.len() - 1);
            let out = suggest_list(ctx, theme::look(), "people-name", t.rect, &views, pick, |ui, i, r| match &faces[i] {
                Some(p) => self.lead_face(ctx, store, ui, p, r),
                None => {
                    if let Some(img) = crate::icons::icon_in("add", theme::text_dim()) {
                        img.paint_at(ui, r.shrink(6.0));
                    }
                }
            });
            house::target(ctx, "people:name-list", out.area);
            for (i, r) in out.rows.iter().enumerate() {
                house::target(ctx, &format!("people:name-row:{i}"), *r);
            }
            self.alb.ppl.list_above = out.above;
            act = out.picked.map(|i| row_act(&rows[i], &c.name));
        }
        if act.is_none() && enter {
            act = rows.get(self.alb.ppl.pick.min(rows.len().saturating_sub(1))).map(|r| row_act(r, &c.name));
        }
        if act.is_none() && t.lost_focus() {
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            act = Some(name_decision(esc, &self.alb.ppl.text, &c.name, &self.alb.ppl.named, &c.id));
        }
        let Some(act) = act else { return };
        self.alb.ppl.editing = None;
        self.alb.ppl.pick = 0;
        ctx.memory_mut(|m| m.surrender_focus(id));
        match act {
            NameAct::Nothing => {}
            NameAct::Save(name) => self.save_name(ctx, store, &c.id, name),
            NameAct::Ask(into) => {
                if let Some(into) = self.alb.ppl.named.iter().find(|p| p.id == into).cloned() {
                    let typed = self.alb.ppl.text.trim().to_string();
                    self.alb.ppl.exists = Some(Exists { from: c.clone(), into, typed });
                }
            }
        }
    }

    fn lead_face(&mut self, ctx: &egui::Context, store: &Backend, ui: &Ui, p: &Card, r: Rect) {
        let painter = ui.painter_at(r.expand(1.0));
        let centre: Pos2 = r.center();
        match (&p.cover, p.bx) {
            (Some((id, v)), Some(bx)) => self.face_ui(ctx, store, &painter, (id, v, bx), p.face, centre, r.width() / 2.0),
            _ => {
                painter.circle_filled(centre, r.width() / 2.0, theme::menu_hover());
            }
        }
    }

    /// Save `name` for the entry `id` (today's name call) and show it at once.
    pub(super) fn save_name(&mut self, ctx: &egui::Context, store: &Backend, id: &str, name: String) {
        self.people_send(ctx, store, &format!("api/photos/people/{id}/name"), json!({"name": name}), Some("save that name"));
        let open = self.alb.open.as_mut().filter(|o| o.id == id);
        for o in self.alb.ppl.named.iter_mut().chain(self.alb.ppl.groups.iter_mut()).chain(open).filter(|o| o.id == id) {
            o.name = name.clone();
        }
    }

    /// "Sam already exists": Keep separate saves the name, Merge joins the pictures into Sam.
    pub(super) fn exists_ui(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(ex) = self.alb.ppl.exists.clone() else { return };
        let (title, body) = exists_words(&ex.from, &ex.into);
        let ans = self.join_dialog(ctx, store, "people_name_exists", (&ex.from, &ex.into), (&title, &body), "Keep separate", "people:exists");
        match ans {
            merge::Answer::Go => {
                self.alb.ppl.exists = None;
                self.join(ctx, store, &ex.from, &ex.into);
            }
            merge::Answer::Alt => {
                self.alb.ppl.exists = None;
                if let Some(n) = name_commit(false, &ex.typed, &ex.from.name) {
                    self.save_name(ctx, store, &ex.from.id, n);
                }
            }
            merge::Answer::Close => self.alb.ppl.exists = None,
            merge::Answer::None => {}
        }
    }
}

/// The naming state for the test hook.
#[cfg(any(test, target_arch = "wasm32"))]
pub(super) fn test_state(named: &[Card], text: &str, editing: Option<&str>, pick: usize, above: bool, ex: Option<&Exists>) -> Json {
    let rows: Vec<String> = editing.map_or_else(Vec::new, |id| name_rows(named, id, text).iter().map(|r| row_label(named, r)).collect());
    json!({
        "text": text,
        "rows": rows,
        "pick": pick,
        "above": above,
        "exists": ex.map(|e| {
            let (title, body) = exists_words(&e.from, &e.into);
            json!({"from": e.from.id, "into": e.into.id, "typed": e.typed, "title": title, "body": body})
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str, name: &str, count: u64) -> Card {
        Card { id: id.into(), name: name.into(), count, ..Default::default() }
    }

    fn people() -> Vec<Card> {
        vec![card("1", "Sarah", 31), card("2", "Sam", 214), card("3", "Ann Sa", 3), card("4", "Bob", 9), card("9", "Sa", 2)]
    }

    #[test]
    fn naming_list_is_exact_then_prefix_then_new_person_last() {
        let named = people();
        let rows = name_rows(&named, "g1", "Sa");
        let labels: Vec<String> = rows.iter().map(|r| row_label(&named, r)).collect();
        assert_eq!(labels, ["Sa", "Sarah", "Sam", "Ann Sa", "New person \u{201c}Sa\u{201d}"]);
        // Never lists itself; nothing typed, no list.
        let rows = name_rows(&named, "9", "sa ");
        assert_eq!(rows.first(), Some(&NameRow::Person("1".into())));
        assert_eq!(rows.last(), Some(&NameRow::New("sa".into())));
        assert!(name_rows(&named, "g1", "  ").is_empty());
        assert_eq!(name_rows(&named, "g1", "Zed"), [NameRow::New("Zed".into())]);
    }

    #[test]
    fn an_existing_name_asks_before_saving() {
        let named = people();
        assert_eq!(name_decision(false, "sam ", "", &named, "g1"), NameAct::Ask("2".into()));
        assert_eq!(name_decision(false, "Mae", "", &named, "g1"), NameAct::Save("Mae".into()));
        assert_eq!(name_decision(true, "Sam", "", &named, "g1"), NameAct::Nothing);
        assert_eq!(name_decision(false, "Sam", "Sam", &named, "2"), NameAct::Nothing);
        // Renaming Bob to Sam asks the same.
        assert_eq!(name_decision(false, "Sam", "Bob", &named, "4"), NameAct::Ask("2".into()));
        assert_eq!(row_act(&NameRow::Person("2".into()), ""), NameAct::Ask("2".into()));
        assert_eq!(row_act(&NameRow::New("Sam".into()), ""), NameAct::Save("Sam".into()));
        assert_eq!(row_act(&NameRow::New("Bob".into()), "Bob"), NameAct::Nothing);
    }

    /// Rendered: renaming, the last letters and Enter in ONE frame save the whole name (the list
    /// used to be read before the box took this frame's typing: "Twelve" saved as "Pp").
    #[test]
    fn kittest_typing_and_enter_in_one_frame_saves_the_whole_name() {
        let store = Backend::default();
        let mut p = PhotoMode::default();
        let me = card("p1", "Pp", 3);
        p.alb.ppl.named = vec![me.clone(), card("p2", "Sam", 9)];
        p.alb.ppl.text = "Pp".into();
        p.alb.ppl.focus = true;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(800.0, 600.0)).build_ui_state(
            move |ui, p: &mut PhotoMode| {
                let ctx = ui.ctx().clone();
                p.name_box(ui, &ctx, &store, &me, None, &["name field"]);
            },
            p,
        );
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        theme::install(&h.ctx);
        h.run_steps(3);
        // Rename selected "Pp": typing replaces it, Enter in the same frame.
        h.event(egui::Event::Text("Twelve".into()));
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        assert_eq!(h.state().alb.ppl.named[0].name, "Twelve");
    }

    #[test]
    fn exists_words_match_the_mockup() {
        let (t, b) = exists_words(&card("g1", "", 14), &card("2", "Sam", 214));
        assert_eq!(t, "Sam already exists");
        assert_eq!(b, "Join these 14 pictures into Sam? You can undo this.");
        assert_eq!(exists_words(&card("g1", "", 1), &card("2", "Sam", 2)).1, "Join this picture into Sam? You can undo this.");
    }
}
