//! The people picker (card 118): a dialog with one row per account, a tick for "has it" and
//! Can change / Can view, a search box once there are more than [`SEARCH_FROM`] people, and
//! Cancel / Done. People who had access when it opened are listed first (they do not jump when
//! ticked). Settings > Folders uses it for server folders; Drive, Docs, Slides and Photos share
//! dialogs are meant to reuse it, so it knows nothing about folders: the caller gives the title,
//! the line under it and what the tick means, and reads [`PeoplePicker::changes`] after Done.

use std::collections::BTreeMap;

use super::{Look, dialog_footer, search_field};
use crate::current::{space, text};
use egui::{Color32, CornerRadius, Frame, Margin, Rect, RichText, vec2};

/// More people than this and the search box shows.
pub const SEARCH_FROM: usize = 8;
/// One person row's height.
pub const ROW: f32 = 52.0;
/// Rows seen before the list scrolls.
const ROWS_SEEN: f32 = 7.0;

/// What a ticked person may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Change,
    View,
}

impl Access {
    /// What a newly ticked person starts with (card 541); it is raised by hand for those who need it.
    const NEW_TICK: Access = Access::View;

    pub fn label(self) -> &'static str {
        match self {
            Access::Change => "Can change",
            Access::View => "Can view",
        }
    }
    /// The word the server uses ("change" / "view").
    pub fn word(self) -> &'static str {
        match self {
            Access::Change => "change",
            Access::View => "view",
        }
    }
}

/// One account in the list.
#[derive(Clone, Debug)]
pub struct PickPerson {
    pub username: String,
    /// Shown name ("James"); empty = the username.
    pub name: String,
    /// Saved avatar colour ("#RRGGBB" or empty).
    pub colour: String,
    /// This is the signed-in person: "(you)" after the name.
    pub you: bool,
    /// This is the server's owner: "Owner" beside the menu.
    pub owner: bool,
}

impl PickPerson {
    fn shown(&self) -> &str {
        if self.name.is_empty() { &self.username } else { &self.name }
    }
}

/// What the user did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Answer {
    #[default]
    Open,
    /// Cancel, Escape or a click outside: nothing changes.
    Cancel,
    /// Done: read [`PeoplePicker::changes`].
    Done,
}

/// Where things were drawn, for test hooks (screen rects).
#[derive(Clone, Debug, Default)]
pub struct PickerOut {
    pub answer: Answer,
    pub dialog: Option<Rect>,
    pub search: Option<Rect>,
    /// username, tick, access menu, in list order (only rows drawn).
    pub rows: Vec<(String, Rect, Rect)>,
    /// Cancel, Done.
    pub buttons: Vec<Rect>,
    /// The open access menu's choices: username, "change"/"view", rect.
    pub options: Vec<(String, &'static str, Rect)>,
}

/// The picker's state; keep it while the dialog is open.
#[derive(Clone, Debug)]
pub struct PeoplePicker {
    pub title: String,
    pub line: String,
    pub people: Vec<PickPerson>,
    pub search: String,
    /// Who has it now (ticks as they are in the dialog).
    pub chosen: BTreeMap<String, Access>,
    /// Who had it when the dialog opened.
    start: BTreeMap<String, Access>,
    /// Access shown for people not ticked (their menu is dim, it applies when ticked).
    unticked: BTreeMap<String, Access>,
}

impl PeoplePicker {
    pub fn new(title: &str, line: &str, people: Vec<PickPerson>, has: BTreeMap<String, Access>) -> Self {
        PeoplePicker {
            title: title.into(),
            line: line.into(),
            people,
            search: String::new(),
            chosen: has.clone(),
            start: has,
            unticked: BTreeMap::new(),
        }
    }

    /// Indexes into `people` in list order: who had it at the start first, then everyone else,
    /// each by name; only those matching the search (name or username, any case).
    pub fn order(&self) -> Vec<usize> {
        let q = self.search.trim().to_lowercase();
        let mut idx: Vec<usize> = (0..self.people.len())
            .filter(|&i| {
                let p = &self.people[i];
                q.is_empty() || p.shown().to_lowercase().contains(&q) || p.username.to_lowercase().contains(&q)
            })
            .collect();
        idx.sort_by_key(|&i| {
            let p = &self.people[i];
            (!self.start.contains_key(&p.username), p.shown().to_lowercase())
        });
        idx
    }

    /// "5 of 30 have it", plus " · 3 match “an”" while searching.
    pub fn count_line(&self) -> String {
        let have = self.people.iter().filter(|p| self.chosen.contains_key(&p.username)).count();
        let mut s = format!("{have} of {} have it", self.people.len());
        let q = self.search.trim();
        if !q.is_empty() {
            s.push_str(&format!(" \u{b7} {} match \u{201c}{q}\u{201d}", self.order().len()));
        }
        s
    }

    /// Tick or untick a person (what a click on their box does).
    pub fn toggle(&mut self, username: &str) {
        if let Some(a) = self.chosen.remove(username) {
            self.unticked.insert(username.into(), a);
        } else {
            let a = self.unticked.remove(username).unwrap_or(Access::NEW_TICK);
            self.chosen.insert(username.into(), a);
        }
    }

    /// Set a ticked person's access (an unticked one keeps it for when ticked).
    pub fn set_access(&mut self, username: &str, a: Access) {
        if let Some(x) = self.chosen.get_mut(username) {
            *x = a;
        } else {
            self.unticked.insert(username.into(), a);
        }
    }

    fn access_of(&self, username: &str) -> Access {
        self.chosen.get(username).or_else(|| self.unticked.get(username)).copied().unwrap_or(Access::NEW_TICK)
    }

    /// What Done changes, by username: `Some(access)` = give (or change access), `None` = take off.
    pub fn changes(&self) -> Vec<(String, Option<Access>)> {
        let mut out = Vec::new();
        for (u, a) in &self.chosen {
            if self.start.get(u) != Some(a) {
                out.push((u.clone(), Some(*a)));
            }
        }
        for u in self.start.keys() {
            if !self.chosen.contains_key(u) {
                out.push((u.clone(), None));
            }
        }
        out
    }

    /// Draws the dialog (a modal, 520 px or the window less margins).
    pub fn show(&mut self, ctx: &egui::Context, look: &Look, id: &str) -> PickerOut {
        let mut out = PickerOut::default();
        let frame = Frame::new()
            .fill(look.card)
            .inner_margin(Margin::same(space::XL as i8))
            .corner_radius(CornerRadius::same(super::DIALOG_RADIUS))
            .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: Color32::from_black_alpha(60) });
        let width = (ctx.content_rect().width() - 2.0 * space::XL - 48.0).clamp(280.0, 472.0);
        let shown = egui::Modal::new(egui::Id::unique(("starbase_people_picker", id))).frame(frame).show(ctx, |ui| {
            ui.set_width(width);
            ui.label(RichText::new(&self.title).size(text::TITLE).color(look.text));
            ui.add_space(space::S);
            super::dim_sentence(ui, look, &self.line);
            ui.add_space(space::L);
            if self.people.len() > SEARCH_FROM {
                let r = search_field(ui, look, &format!("{id}:search"), &mut self.search, "Search people");
                out.search = Some(r.rect);
                ui.add_space(space::L);
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("People").size(text::BODY).color(look.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(self.count_line()).size(text::NOTE).color(look.dim));
                });
            });
            ui.add_space(space::S);
            let order = self.order();
            let same = crate::people::SameNames::of_people(self.people.iter().map(|p| (p.shown(), p.username.as_str())));
            let mut toggle = None;
            let mut options = Vec::new();
            let mut set = None;
            super::window_scroll((id, "people"), ROW * ROWS_SEEN).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if order.is_empty() {
                    ui.label(RichText::new("No one matches").size(text::BODY).color(look.dim));
                }
                for i in order {
                    let p = self.people[i].clone();
                    let mut on = self.chosen.contains_key(&p.username);
                    let access = self.access_of(&p.username);
                    let r = ui.allocate_ui_with_layout(vec2(ui.available_width(), ROW), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        // Also in the unseen first frame, that only measures: else the window is seen to move.
                        ui.set_min_height(ROW);
                        ui.spacing_mut().item_spacing.x = space::M;
                        let tick = ui.checkbox(&mut on, "");
                        let named = format!("Give {}", p.shown());
                        tick.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, &named));
                        if tick.changed() {
                            toggle = Some(p.username.clone());
                        }
                        super::avatar(ui, p.shown(), &p.colour, 28.0);
                        let menu = ui
                            .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.add_space(space::S);
                                let ink = if on { look.text } else { look.dim };
                                let menu = egui::ComboBox::from_id_salt((id, "access", &p.username))
                                    .width(128.0)
                                    .icon(move |ui, r, _v, _open| super::paint_dropdown_arrow(ui.painter(), r.center(), ink))
                                    .selected_text(RichText::new(access.label()).color(ink))
                                    .show_ui(ui, |ui| {
                                        for a in [Access::Change, Access::View] {
                                            let o = ui.selectable_label(access == a, a.label());
                                            options.push((p.username.clone(), a.word(), o.rect));
                                            if o.clicked() {
                                                set = Some((p.username.clone(), a));
                                            }
                                        }
                                    })
                                    .response;
                                let what = format!("Access for {}", p.shown());
                                menu.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &what));
                                if p.owner {
                                    ui.label(RichText::new("Owner").size(text::NOTE).color(look.dim));
                                }
                                let tag = same.username_shown(&p.name, &p.username, &self.search);
                                let room = ui.available_width();
                                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    let who = super::PersonName { name: &p.name, username: &p.username, you: p.you, tag, gone: false };
                                    super::person_name(ui, look, who, room);
                                });
                                menu.rect
                            })
                            .inner;
                        (tick.rect, menu)
                    });
                    let (tick, menu) = r.inner;
                    out.rows.push((p.username.clone(), tick, menu));
                }
            });
            out.options = options;
            if let Some(u) = toggle {
                self.toggle(&u);
            }
            if let Some((u, a)) = set {
                self.set_access(&u, a);
            }
            if self.people.len() > SEARCH_FROM {
                ui.add_space(space::S);
                ui.label(RichText::new("Scroll or search for more. People with the folder are listed first.").size(text::NOTE).color(look.dim));
            }
            dialog_footer(ui, look, &["Cancel", "Done"], true)
        });
        out.dialog = Some(shown.response.rect);
        out.buttons = shown.inner.iter().map(|r| r.rect).collect();
        out.answer = if shown.inner.get(1).is_some_and(|r| r.clicked()) {
            Answer::Done
        } else if shown.inner.first().is_some_and(|r| r.clicked()) || shown.should_close() {
            Answer::Cancel
        } else {
            Answer::Open
        };
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    fn people(n: usize) -> Vec<PickPerson> {
        const NAMES: [&str; 30] = [
            "Alex", "Aurelie", "Bea", "Cal", "Claude", "Dana", "Eli", "Fay", "Gus", "Hana", "Ivan", "James", "Jo", "Kit", "Lou", "Max", "Ned", "Ola",
            "Pip", "Quin", "Rae", "Sam", "Tess", "Uma", "Vic", "Wren", "Xia", "Yan", "Zed", "Zoe",
        ];
        NAMES[..n]
            .iter()
            .map(|n| PickPerson { username: n.to_lowercase(), name: n.to_string(), colour: String::new(), you: *n == "James", owner: *n == "James" })
            .collect()
    }

    fn has(list: &[(&str, Access)]) -> BTreeMap<String, Access> {
        list.iter().map(|(u, a)| (u.to_string(), *a)).collect()
    }

    fn mockup_30() -> PeoplePicker {
        let h =
            has(&[("aurelie", Access::Change), ("claude", Access::View), ("dana", Access::Change), ("james", Access::Change), ("jo", Access::View)]);
        PeoplePicker::new("Share \"Fedora Desktop Dump\"", "People you tick see this server folder under Drive folders.", people(30), h)
    }

    #[test]
    fn people_with_access_come_first_and_stay_put_when_ticked() {
        let mut p = mockup_30();
        let names = |p: &PeoplePicker| p.order().iter().take(7).map(|&i| p.people[i].username.clone()).collect::<Vec<_>>();
        assert_eq!(names(&p), ["aurelie", "claude", "dana", "james", "jo", "alex", "bea"]);
        assert_eq!(p.count_line(), "5 of 30 have it");
        p.toggle("alex");
        p.toggle("claude");
        assert_eq!(names(&p), ["aurelie", "claude", "dana", "james", "jo", "alex", "bea"]);
        assert_eq!(p.count_line(), "5 of 30 have it");
        let ch = p.changes();
        assert!(ch.contains(&("alex".into(), Some(Access::View))) && ch.contains(&("claude".into(), None)) && ch.len() == 2, "{ch:?}");
    }

    #[test]
    fn search_filters_and_counts_matches() {
        let mut p = mockup_30();
        p.search = "an".into();
        let names: Vec<_> = p.order().iter().map(|&i| p.people[i].username.clone()).collect();
        assert_eq!(names, ["dana", "hana", "ivan", "yan"]);
        assert_eq!(p.count_line(), "5 of 30 have it \u{b7} 4 match \u{201c}an\u{201d}");
    }

    #[test]
    fn access_change_and_untick_keep_the_choice() {
        let mut p = mockup_30();
        p.set_access("jo", Access::Change);
        assert_eq!(p.changes(), vec![("jo".to_string(), Some(Access::Change))]);
        p.set_access("bea", Access::View);
        p.toggle("bea");
        assert_eq!(p.chosen.get("bea"), Some(&Access::View));
        p.toggle("bea");
        p.set_access("jo", Access::View);
        assert!(p.changes().is_empty());
    }

    #[test]
    fn dialog_with_30_people_has_search_scrolls_and_fits() {
        for look in [&Look::LIGHT, &Look::DARK] {
            for (w, hgt) in [(1280.0, 720.0), (640.0, 720.0)] {
                let mut h = Harness::builder().with_size(vec2(w, hgt)).build_ui_state(
                    |ui, st: &mut (PeoplePicker, PickerOut)| {
                        let ctx = ui.ctx().clone();
                        st.1 = st.0.show(&ctx, look, "t");
                    },
                    (mockup_30(), PickerOut::default()),
                );
                h.run();
                let out = &h.state().1;
                let win = Rect::from_min_size(egui::Pos2::ZERO, vec2(w, hgt));
                assert!(out.search.is_some(), "search shown for 30");
                let d = out.dialog.unwrap();
                assert!(win.contains_rect(d), "dialog {d:?} in {w}x{hgt}");
                assert_eq!(out.buttons.len(), 2);
                assert!(out.buttons[0].left() < out.buttons[1].left(), "Cancel left of Done");
                assert_eq!(out.rows.first().map(|r| r.0.as_str()), Some("aurelie"));
                assert_eq!(out.answer, Answer::Open);
            }
        }
    }

    #[test]
    fn three_people_no_search_and_done_reports() {
        let h3 = has(&[("aurelie", Access::Change), ("james", Access::Change)]);
        let pick = PeoplePicker::new(
            "Share",
            "line",
            people(30).into_iter().filter(|p| ["aurelie", "james", "claude"].contains(&p.username.as_str())).collect(),
            h3,
        );
        let mut h = Harness::builder().with_size(vec2(1280.0, 720.0)).build_ui_state(
            |ui, st: &mut (PeoplePicker, PickerOut)| {
                let ctx = ui.ctx().clone();
                // Keep the answer: the frames after the click draw the dialog closed-and-reopened as Open.
                let keep = st.1.answer;
                st.1 = st.0.show(&ctx, &Look::LIGHT, "t");
                if st.1.answer == Answer::Open {
                    st.1.answer = keep;
                }
            },
            (pick, PickerOut::default()),
        );
        h.run();
        assert!(h.state().1.search.is_none());
        let order: Vec<_> = h.state().1.rows.iter().map(|r| r.0.clone()).collect();
        assert_eq!(order, ["aurelie", "james", "claude"]);
        let done = h.state().1.buttons[1].center();
        h.event(egui::Event::PointerMoved(done));
        h.event(egui::Event::PointerButton { pos: done, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
        h.event(egui::Event::PointerButton { pos: done, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
        h.run();
        assert_eq!(h.state().1.answer, Answer::Done);
    }
}
