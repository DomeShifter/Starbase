//! The drawing of the Share window (card 355): title, the fixed status line, one search with "Add as",
//! the scrolling list (people with access, matches without, "+ name" chips, the Link access card)
//! and the fixed bottom bar. The model and every rule are in share_dialog.rs; this file only draws
//! and passes clicks to it.

use super::*;
use crate::current::size;
use crate::people::SameNames;
use crate::ui::{MenuChoice, PersonName, menu_choices, person_name};
use egui::{Align, Layout, Sense, Ui};

/// Window height taken by what does not scroll (title, status line, search, bottom bar, margins).
const CHROME: f32 = 360.0;
/// Width of Copy link (needs sign-in) and of Cancel + Save, for sharing out the bottom bar.
const COPY_W: f32 = 215.0;
const BUTTONS_W: f32 = 170.0;

/// What clicks in the list asked for, applied after the list is drawn.
#[derive(Default)]
struct Acts {
    set: Option<(String, Option<Role>)>,
    keep: Option<String>,
    add: Option<String>,
}

/// Height of a chip and the least room a name keeps beside one; with less, the chip goes under it.
const CHIP_H: f32 = 22.0;
const NAME_MIN: f32 = 72.0;

/// The coloured band of a person's row: even room above and below everything in it.
fn band(row: Rect) -> Rect {
    row.shrink2(vec2(0.0, 1.0))
}

/// The name of `p` in a list where `same` names need the username behind them.
fn named<'a>(p: &'a SharePerson, same: &SameNames, search: &str) -> PersonName<'a> {
    let tag = same.username_shown(&p.name, &p.username, search);
    PersonName { name: &p.name, username: &p.username, you: p.you, tag, gone: false }
}

impl ShareDialog {
    /// Draws the window (a modal, its top edge fixed so it never jumps while people are added).
    pub fn show(&mut self, ctx: &egui::Context, look: &Look, id: &str) -> ShareOut {
        let mut out = ShareOut::default();
        let screen = ctx.content_rect();
        let width = (screen.width() - 2.0 * space::XL - 48.0).clamp(280.0, 472.0);
        let top = (screen.height() * 0.05).clamp(space::XL, 40.0);
        let fold = screen.height() < FOLD_BELOW && self.kind != Kind::Album;
        // A menu that is open takes the first Escape by itself.
        let menu_was_open = egui::Popup::is_any_open(ctx);
        let frame = Frame::new()
            .fill(look.dialog)
            .inner_margin(Margin::same(space::XL as i8))
            .corner_radius(CornerRadius::same(crate::ui::DIALOG_RADIUS))
            .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: Color32::from_black_alpha(60) });
        let mid = egui::Id::unique(("starbase_share_dialog", id));
        let modal = egui::Modal::new(mid).area(egui::Modal::default_area(mid).anchor(egui::Align2::CENTER_TOP, vec2(0.0, top))).frame(frame);
        let esc = crate::typing::escape_pressed(ctx);
        let mut close = false;
        let shown = modal.show(ctx, |ui| {
            ui.set_width(width);
            // Card 294: the design face, sizes and spacing, whatever the app installed.
            crate::ui::shared_style(ui);
            let title = format!("Share \"{}\"", self.name);
            let (g, _) = crate::ui::one_line(ui.painter(), &title, crate::ui::ui_font(ui.style(), text::TITLE), look.text, width);
            ui.label(RichText::new(g.text()).size(text::TITLE).color(look.text));
            if let Some(h) = self.kind.hint() {
                ui.label(RichText::new(h).size(text::NOTE).color(look.dim));
            }
            ui.add_space(space::S);
            if !self.loaded {
                let words = self.error.as_deref().unwrap_or("Loading\u{2026}");
                let wrong = self.error.is_some();
                ui.add(egui::Label::new(RichText::new(words).size(text::BODY).color(if wrong { look.danger } else { look.dim })).selectable(wrong));
                let labels: &[&str] = if self.error.is_some() { &["Close", "Try again"] } else { &["Close"] };
                let b = crate::ui::dialog_footer(ui, look, labels, true);
                out.buttons = b.iter().map(|r| r.rect).collect();
                if b.first().is_some_and(|r| r.clicked()) {
                    out.event = Some(ShareEvent::Close);
                } else if b.get(1).is_some_and(|r| r.clicked()) {
                    out.event = Some(ShareEvent::Retry);
                }
                return;
            }
            if self.busy {
                // What is picked now is not in the Save under way, and would go with the window.
                ui.disable();
            }
            self.draw_status(ui, look, &mut out);
            ui.add_space(space::S);
            if self.can_add() {
                self.draw_search(ui, look, id, width, &mut out);
                ui.add_space(space::S);
            }
            // Only the middle scrolls; the title, status line, search and bottom bar stay put.
            let list_h = (screen.height() - 2.0 * top - CHROME).clamp(ROW * 3.0, ROW * 11.0);
            let mut acts = Acts::default();
            egui::ScrollArea::vertical().id_salt((id, "share_people")).max_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                self.draw_list(ui, look, id, &mut acts, &mut out);
                ui.add_space(space::S);
                self.draw_link_card(ui, look, id, fold, &mut out);
            });
            if let Some(u) = acts.keep {
                self.keep(&u);
            }
            if let Some((u, to)) = acts.set {
                self.set(&u, to);
            }
            if let Some(u) = acts.add {
                self.add(&u);
            }
            if self.copy_failed {
                ui.add_space(space::S);
                let mut url = self.link_url.clone();
                ui.add(egui::TextEdit::singleline(&mut url).desired_width(f32::INFINITY));
                let words = "Couldn't copy here: select the link above and press Ctrl+C.";
                out.copy_says = Some((words, ui.label(RichText::new(words).size(text::NOTE).color(look.dim)).rect));
            }
            if let Some(e) = &self.error {
                ui.add(crate::ui::copyable(RichText::new(e).size(text::NOTE).color(look.danger)));
            }
            self.draw_bottom(ui, look, width, &mut out, &mut close);
        });
        out.dialog = Some(shown.response.rect);
        if self.discard {
            let line = format!("{} won't be saved.", self.summary());
            let (a, rects) = question_dialog(ctx, look, &format!("{id}:discard"), "Discard changes?", &line, "Keep editing", "Discard");
            out.discard = rects;
            match a {
                Confirm::Yes => out.event = Some(ShareEvent::Close),
                Confirm::Cancel => self.discard = false,
                Confirm::Open => {}
            }
        } else if close || (shown.should_close() && out.event.is_none()) {
            if !self.loaded {
                out.event = Some(ShareEvent::Close);
            } else if close {
                self.close_asked(&mut out);
            } else if esc && menu_was_open {
                // The menu closed itself.
            } else if esc {
                if self.escape() == EscapeStep::Close {
                    out.event = Some(ShareEvent::Close);
                }
            } else {
                self.close_asked(&mut out);
            }
        }
        out
    }

    /// The fixed line: lock / group / globe and who can open it; amber while the public link is on.
    fn draw_status(&self, ui: &mut Ui, look: &Look, out: &mut ShareOut) {
        let st = self.status();
        let (fill, ink) = if st.warn { crate::ui::access::warn_colours(look) } else { (look.hover, look.text) };
        let paint: fn(&Ui, Rect, Color32) = match st.kind {
            StatusKind::Restricted => lock_icon,
            StatusKind::Group => group_icon,
            StatusKind::Public => globe_icon,
        };
        let r = Frame::new().fill(fill).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                paint(ui, ir, ink);
                let weight = if st.warn { RichText::new(&st.text).strong() } else { RichText::new(&st.text) };
                ui.add(egui::Label::new(weight.size(text::NOTE).color(ink)).truncate());
            });
        });
        out.status = Some(r.response.rect);
        out.status_text = st.text;
    }

    /// One search box over everyone, with "Add as" beside it (under it when narrow).
    fn draw_search(&mut self, ui: &mut Ui, look: &Look, id: &str, width: f32, out: &mut ShareOut) {
        let narrow = width < 400.0;
        let hint = self.search_hint();
        let mut field = None;
        if narrow {
            field = Some(search_field_painted(ui, look, &format!("{id}:search"), &mut self.search, &hint, search_icon));
            ui.add_space(space::XS);
            ui.horizontal(|ui| self.add_as_menu(ui, look, id, out));
        } else {
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 150.0).max(120.0);
                ui.allocate_ui_with_layout(vec2(w, size::BUTTON_HEIGHT), Layout::left_to_right(Align::Center), |ui| {
                    field = Some(search_field_painted(ui, look, &format!("{id}:search"), &mut self.search, &hint, search_icon));
                });
                self.add_as_menu(ui, look, id, out);
            });
        }
        let Some(r) = field else { return };
        out.search = Some(r.rect);
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.add_first();
        }
        if self.refocus {
            r.request_focus();
            self.refocus = false;
        }
    }

    /// "Add as [Can view v]".
    fn add_as_menu(&mut self, ui: &mut Ui, look: &Look, id: &str, out: &mut ShareOut) {
        ui.label(RichText::new("Add as").size(text::NOTE).color(look.dim));
        let choices = self.add_choices();
        let kind = self.kind;
        let now = self.add_as;
        let mut pick = None;
        let m = house_dropdown(ui, look, (id, "share_add_as"), 128.0, true, RichText::new(kind.label(now)).size(text::BODY).color(look.text), |ui| {
            crate::ui::shared_style(ui);
            let rows = choices.iter().map(|&r| MenuChoice::new(kind.label(r), kind.role_note(r), r == now)).collect();
            for (o, r) in menu_choices(ui, look, rows).into_iter().zip(choices) {
                out.add_as_options.push((kind.word(Some(r)), o.rect));
                if o.clicked() {
                    pick = Some(r);
                }
            }
        });
        m.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Add as"));
        out.add_as = Some(m.rect);
        if let Some(r) = pick {
            self.set_add_as(r);
        }
    }

    /// The list: "Who has access" (or "Has access" / "No access" while typing), then the chips.
    fn draw_list(&mut self, ui: &mut Ui, look: &Look, id: &str, acts: &mut Acts, out: &mut ShareOut) {
        let (has, none) = self.groups();
        let typed = !self.search.trim().is_empty();
        let head = |ui: &mut Ui, t: &str| {
            ui.add_space(space::XS);
            ui.label(RichText::new(t).size(text::NOTE).strong().color(look.text));
            ui.add_space(space::XS);
        };
        let matches = |n: usize| format!("{n} {}", if n == 1 { "match" } else { "matches" });
        if typed {
            head(ui, &format!("Has access \u{b7} {}", matches(has.len())));
            if has.is_empty() {
                ui.label(RichText::new("Nobody with access matches").size(text::BODY).color(look.dim));
            }
        } else {
            head(ui, &self.access_line());
        }
        let adding = self.added.iter().any(|u| self.start(u).is_none() && self.ticked(u));
        if adding {
            let note = if self.kind == Kind::Drive { DRIVE_SHARED_NOTE } else { SHARED_NOTE };
            out.note = Some(ui.label(RichText::new(note).size(text::NOTE).color(look.dim)).rect);
        }
        let same = SameNames::of_people(self.people.iter().map(|p| (p.shown(), p.username.as_str())));
        let mut first_new = true;
        for i in has {
            let p = self.people[i].clone();
            let new = self.start(&p.username).is_none() && self.ticked(&p.username);
            let r = self.has_row(ui, look, id, &p, &same, acts, out);
            if new && std::mem::take(&mut first_new) && self.scroll_new {
                r.scroll_to_me(Some(Align::TOP));
                self.scroll_new = false;
            }
        }
        if typed {
            ui.add_space(space::S);
            head(ui, &format!("No access \u{b7} {}", matches(none.len())));
            if none.is_empty() {
                let q = self.search.trim();
                let words = if self.people.iter().all(|p| !Self::matches(p, &q.to_lowercase())) {
                    format!("No account called \u{201c}{q}\u{201d}. Only people with an account on this server can be added.")
                } else {
                    "Everyone who matches already has access".to_string()
                };
                crate::ui::dim_sentence(ui, look, &words);
            } else if self.can_add() {
                ui.label(
                    RichText::new(format!("Click or Enter adds the first as {}", self.kind.label(self.add_as))).size(text::NOTE).color(look.dim),
                );
                ui.add_space(space::S);
            }
            for (n, i) in none.into_iter().enumerate() {
                let p = self.people[i].clone();
                self.no_access_row(ui, look, id, &p, &same, n == 0, acts, out);
            }
        } else if let Some(chips) = self.chips().filter(|c| !c.is_empty()) {
            ui.add_space(space::S);
            head(ui, "Others on this server \u{b7} no access \u{b7} click to add");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(space::S, space::S);
                for i in chips {
                    let p = &self.people[i];
                    let tag = if named(p, &same, "").tag { format!(" ({})", p.username) } else { String::new() };
                    let c = ui.add(chip(look, &format!("+ {}{tag}", p.shown()), false));
                    let c = c.on_hover_text(crate::people::user_hint(&p.username));
                    out.chips.push((p.username.clone(), c.rect));
                    if c.clicked() {
                        acts.add = Some(p.username.clone());
                    }
                }
            });
        }
        if self.search.trim().is_empty() && self.people.len() <= 1 {
            ui.label(RichText::new("No one else has an account on this server yet").size(text::BODY).color(look.dim));
        }
    }

    /// A person with access: role menu, or Owner / a lock for people you can't change; New, Was …
    /// and Will be removed (with Keep) marks until Save. Everything stands on the row's centre line.
    #[allow(clippy::too_many_arguments)]
    fn has_row(&self, ui: &mut Ui, look: &Look, id: &str, p: &SharePerson, same: &SameNames, acts: &mut Acts, out: &mut ShareOut) -> egui::Response {
        let u = p.username.as_str();
        let owner = self.is_owner(u);
        let on = self.ticked(u);
        let start = self.start(u);
        let role = self.shown_role(u);
        let new = start.is_none() && on;
        let removed = start.is_some() && !on;
        let changed = start.is_some() && on && !owner && role != start;
        let kind = self.kind;
        let mark = if new {
            Some(("New".to_string(), None))
        } else if changed {
            Some((format!("Was {}", kind.label(start.unwrap_or_default())), None))
        } else if removed {
            Some(("Will be removed".to_string(), Some(look.danger)))
        } else {
            None
        };
        let r = ui.allocate_ui_with_layout(vec2(ui.available_width(), ROW), Layout::left_to_right(Align::Center), |ui| {
            let row = band(ui.max_rect());
            if new {
                ui.painter().rect_filled(row, CornerRadius::same(6), look.selected.gamma_multiply(0.5));
                ui.painter().rect_filled(Rect::from_min_size(row.min, vec2(3.0, row.height())), CornerRadius::same(2), look.accent);
            } else if removed {
                ui.painter().rect_filled(row, CornerRadius::same(6), look.danger.gamma_multiply(0.16));
            }
            ui.spacing_mut().item_spacing.x = space::M;
            ui.add_space(space::S);
            let av = avatar(ui, p.shown(), &p.colour, 28.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(space::S);
                let rects = self.row_control(ui, look, id, p, av.rect, acts, out);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let who = PersonName { gone: removed, ..named(p, same, &self.search) };
                    draw_name(ui, look, who, mark);
                });
                rects
            })
            .inner
        });
        let (action, menu) = r.inner;
        out.rows.push((p.username.clone(), action, menu));
        r.response
    }

    /// The right end of a person's row: Keep, Owner, a locked role or the role menu.
    #[allow(clippy::too_many_arguments)]
    fn row_control(&self, ui: &mut Ui, look: &Look, id: &str, p: &SharePerson, av: Rect, acts: &mut Acts, out: &mut ShareOut) -> (Rect, Rect) {
        let u = p.username.as_str();
        let (owner, start, role, kind) = (self.is_owner(u), self.start(u), self.shown_role(u), self.kind);
        if start.is_some() && !self.ticked(u) {
            let k = ui.add(secondary_button(look, "Keep"));
            if k.clicked() {
                acts.keep = Some(u.to_string());
            }
            return (k.rect, Rect::NOTHING);
        }
        if owner || !self.may_edit(u) {
            let w = if owner { role_label(Role::Owner) } else { kind.label(start.unwrap_or_default()) };
            let t = ui.label(RichText::new(w).size(text::BODY).color(look.dim));
            if !owner {
                let (lr, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                lock_icon(ui, lr, look.dim);
            }
            return (av, t.rect);
        }
        let label = role.map_or("Removed", |r| kind.label(r));
        let choices = self.choices(u);
        let m = house_dropdown(ui, look, (id, "share_role", u), 128.0, true, RichText::new(label).size(text::BODY).color(look.text), |ui| {
            crate::ui::shared_style(ui);
            let rows = choices
                .iter()
                .map(|&c| match c {
                    Some(r) => MenuChoice::new(kind.label(r), kind.role_note(r), role == c),
                    None => MenuChoice { danger: true, ..MenuChoice::new("Remove access", "", role == c) },
                })
                .collect();
            for (o, c) in menu_choices(ui, look, rows).into_iter().zip(choices) {
                out.options.push((p.username.clone(), kind.word(c), o.rect));
                if o.clicked() {
                    acts.set = Some((p.username.clone(), c));
                }
            }
        });
        let what = format!("Access for {}", p.shown());
        m.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &what));
        (av, m.rect)
    }

    /// A match without access: "No access" and Add; clicking the row adds too. The first match is lit.
    #[allow(clippy::too_many_arguments)]
    fn no_access_row(&self, ui: &mut Ui, look: &Look, id: &str, p: &SharePerson, same: &SameNames, first: bool, acts: &mut Acts, out: &mut ShareOut) {
        let u = p.username.as_str();
        let can = self.can_add();
        let r = ui.allocate_ui_with_layout(vec2(ui.available_width(), ROW), Layout::left_to_right(Align::Center), |ui| {
            let row = band(ui.max_rect());
            // First, so the name's hover and the Add button lie on top of it.
            let hit = ui.interact(row, ui.scope_id().with((id, "share_add_row", u)), Sense::click());
            if first && can {
                ui.painter().rect_filled(row, CornerRadius::same(6), look.selected.gamma_multiply(0.5));
            }
            ui.spacing_mut().item_spacing.x = space::M;
            ui.add_space(space::S);
            let av = avatar(ui, p.shown(), &p.colour, 28.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(space::S);
                let add = ui.add_enabled(can, secondary_button(look, "Add"));
                ui.add_enabled(false, chip(look, "No access", false));
                // The name lies on top of the row and can be marked with a drag: a click on it still adds.
                let name = ui.with_layout(Layout::left_to_right(Align::Center), |ui| draw_name(ui, look, named(p, same, &self.search), None)).inner;
                (add.rect, add.clicked() || av.clicked() || name.clicked() || hit.clicked())
            })
            .inner
        });
        let (add, clicked) = r.inner;
        if can && clicked {
            acts.add = Some(u.to_string());
        }
        out.rows.push((u.to_string(), add, Rect::NOTHING));
    }

    /// The Link access card: General access (people signed in here), the album's switch, the
    /// public link. Folded into one "Link settings" row on a short window; absent for kinds with no link.
    fn draw_link_card(&mut self, ui: &mut Ui, look: &Look, id: &str, fold: bool, out: &mut ShareOut) {
        let kind = self.kind;
        if !kind.general() && kind != Kind::Album && self.public.is_none() {
            return;
        }
        let r = Frame::new().fill(look.hover).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = space::S;
            let open = if fold {
                let r = drill_row(ui, look, lock_icon, "Link settings", link_label(self.link), self.link_settings_open);
                out.link_settings = Some(r.rect);
                if r.clicked() {
                    self.link_settings_open = !self.link_settings_open;
                }
                self.link_settings_open
            } else {
                ui.label(RichText::new("Link access").size(text::NOTE).strong().color(look.text));
                true
            };
            if !open {
                return;
            }
            if kind == Kind::Album {
                // The album's own link switch and notes (no General access).
                ui.label(RichText::new(ALBUM_FOLDERS).size(text::NOTE).color(look.dim));
                let mut on = self.link.is_some();
                let r = crate::ui::tick_box(ui, look, &mut on, RichText::new(ALBUM_LINK).size(text::BODY));
                out.general = Some(r.rect);
                if r.changed() {
                    self.link = on.then_some(Role::Viewer);
                }
                if on {
                    ui.label(RichText::new(ALBUM_LINK_NOTE).size(text::NOTE).color(look.dim));
                }
            }
            if kind.general() {
                let choices = self.link_choices();
                let mut pick = None;
                let restricted = self.link.is_none();
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 16.0, look.dialog);
                    if restricted {
                        lock_icon(ui, r.shrink(8.0), look.dim);
                    } else {
                        group_icon(ui, r.shrink(7.0), look.dim);
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        // Leave room for the menu on the right; the words wrap or are cut, never run under it.
                        ui.set_max_width((ui.available_width() - 150.0).max(60.0));
                        ui.add(egui::Label::new(RichText::new("People signed in here").size(text::BODY).color(look.text)).wrap());
                        ui.label(RichText::new(link_sub(self.link)).size(text::NOTE).color(look.dim));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.read_only() {
                            // You may not change it: the current choice as plain text, no menu.
                            ui.label(RichText::new(link_label(self.link)).size(text::BODY).color(look.text));
                            return;
                        }
                        let words = RichText::new(link_label(self.link)).size(text::BODY).color(look.text);
                        let g = house_dropdown(ui, look, (id, "share_general"), 0.0, true, words, |ui| {
                            crate::ui::shared_style(ui);
                            let rows = choices.iter().map(|&c| MenuChoice::new(link_label(c), "", self.link == c)).collect();
                            for (o, c) in menu_choices(ui, look, rows).into_iter().zip(choices.iter().copied()) {
                                out.general_options.push((link_word(c), o.rect));
                                if o.clicked() {
                                    pick = Some(c);
                                }
                            }
                        });
                        g.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "General access"));
                        out.general = Some(g.rect);
                    });
                });
                if let Some(c) = pick {
                    self.link = c;
                }
            }
            self.show_extras(ui, look, &mut out.extras);
        });
        out.link_card = Some(r.response.rect);
    }

    /// The fixed bottom bar: Copy link (needs sign-in), what Save will do, Cancel and Save on ONE line
    /// (the count shortens first; Copy link moves above when the window is too narrow for all three).
    fn draw_bottom(&mut self, ui: &mut Ui, look: &Look, width: f32, out: &mut ShareOut, close: &mut bool) {
        let now = ui.input(|i| i.time);
        if let Some(ok) = crate::copy_out::answered(ui.ctx(), "link") {
            self.copied(ok, now);
        }
        let copied = self.copied_at.is_some_and(|t| now - t < 2.0);
        if self.copied_at.is_some() && !copied {
            self.copied_at = None;
        } else if copied {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        let summary = self.summary();
        let can_save = self.has_changes() && !self.busy;
        let stacked = width < COPY_W + BUTTONS_W + 60.0;
        ui.add_space(space::XL - space::S);
        let mut copy = None;
        let copy_pill = |look: &Look| secondary_button(look, if copied { "Copied" } else { "Copy link (needs sign-in)" }).painted_icon(link_icon);
        // What Save will do sits on its own line above the buttons, wrapped, never cut.
        if !summary.is_empty() {
            let warn = crate::ui::access::warn_colours(look).1;
            ui.add(crate::ui::copyable(RichText::new(&summary).size(text::NOTE).color(warn)).wrap());
            ui.add_space(space::S);
        }
        if stacked {
            copy = Some(ui.add(copy_pill(look)));
            ui.add_space(space::S);
        }
        let read_only = self.read_only();
        let (cancel, save) = ui
            .allocate_ui_with_layout(vec2(ui.available_width(), size::BUTTON_HEIGHT), Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                // A read-only window has no Save at all: just Close.
                let save = (!read_only).then(|| ui.add_enabled(can_save, primary_button(look, "Save")));
                let cancel = ui.add_enabled(!self.busy, secondary_button(look, if read_only { "Close" } else { "Cancel" }));
                if !stacked {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| copy = Some(ui.add(copy_pill(look))));
                }
                (cancel, save)
            })
            .inner;
        out.copy = copy.as_ref().map(|c| c.rect);
        out.copy_says = out.copy_says.or(out.copy.filter(|_| copied).map(|r| ("Copied", r)));
        out.buttons = std::iter::once(cancel.rect).chain(save.as_ref().map(|s| s.rect)).collect();
        if copy.is_some_and(|c| c.clicked()) {
            out.event = Some(ShareEvent::CopyLink);
        } else if save.as_ref().is_some_and(|s| s.clicked()) {
            if let Some(ev) = self.changes() {
                self.busy = true;
                self.error = None;
                out.event = Some(ev);
            }
        } else if cancel.clicked() {
            *close = true;
        }
    }
}

/// The name in the room its row leaves, with its mark ("New", "Was Can view", "Will be removed": in
/// the accent, or in the colour given) behind it, or under it when the window is too narrow for both.
fn draw_name(ui: &mut Ui, look: &Look, who: PersonName<'_>, mark: Option<(String, Option<Color32>)>) -> egui::Response {
    let room = ui.available_width();
    let Some((words, ink)) = mark else {
        return person_name(ui, look, who, room);
    };
    let font = crate::ui::ui_font(ui.style(), text::NOTE);
    let chip_w = ui.painter().layout_no_wrap(words.clone(), font, look.text).size().x + 2.0 * ui.spacing().button_padding.x;
    let button = ink.map_or_else(|| chip(look, &words, true), |c| crate::ui::tone_chip(&words, c));
    let left = room - chip_w - ui.spacing().item_spacing.x;
    if left >= NAME_MIN {
        let name = person_name(ui, look, who, left);
        ui.add_enabled(false, button);
        name
    } else {
        let line = ui.fonts_mut(|f| f.row_height(&crate::ui::ui_font(ui.style(), text::BODY)));
        ui.allocate_ui_with_layout(vec2(room, line + 2.0 + CHIP_H), Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let name = person_name(ui, look, who, room);
            ui.add_enabled(false, button);
            name
        })
        .inner
    }
}
