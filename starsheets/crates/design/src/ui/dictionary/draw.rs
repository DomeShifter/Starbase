//! Drawing the window; what is asked for comes back as [`Act`]s.

use super::*;
use crate::half_written::WindowField;
use crate::ui::{big_dialog::round_button, one_line, ui_font};

/// A part of the window at a fixed place in it.
fn part(ui: &mut Ui, name: &str, r: Rect, layout: Layout) -> Ui {
    ui.new_child(UiBuilder::new().id_salt(name).max_rect(r).layout(layout))
}

impl DictionaryWindow {
    pub(super) fn draw(&mut self, ctx: &Context, parts: &DictionaryParts, book: &Book, covered: bool) -> Vec<Act> {
        let look = parts.look;
        let mut acts = Vec::new();
        let height = HEIGHT.min(ctx.content_rect().height() - 2.0 * PAD);
        let frame = Frame::new()
            .fill(look.dialog)
            .corner_radius(CornerRadius::same(DIALOG_RADIUS))
            .shadow(crate::ui::shadow_of(crate::deep_space::shadow::DIALOG));
        let modal = egui::Modal::new(Id::unique("starbase_dictionary")).frame(frame).backdrop_color(crate::ui::scrim());
        let shown = modal.show(ctx, |ui| {
            let (win, _) = ui.allocate_exact_size(vec2(WIDTH, height), Sense::hover());
            (parts.target)(ctx, "dict:window", win);
            self.floor = height;
            self.top(ui, parts, book, win, &mut acts);
            match (locked(book), book.words().is_empty() && self.line.as_ref().is_none_or(|l| l.word().is_none())) {
                (true, _) => self.no_list(ui, parts, book, win, &mut acts),
                (_, true) => {
                    let below = self.new_word(ui, parts, book, win, &mut acts);
                    self.empty(ui, parts, win, below, &mut acts);
                }
                _ => self.words(ui, parts, book, win, &mut acts),
            }
            self.message(ui, parts, win, &mut acts);
        });
        // Something typed isn't thrown away by a click beside the window.
        if shown.backdrop_response.clicked() && !covered && !self.line.as_ref().is_some_and(Line::typed) {
            acts.push(Act::Close);
        }
        // While the words are read there is no box to type in yet.
        self.opening &= locked(book);
        acts
    }

    /// The title, the cross, "Find a word" and "Add a word".
    fn top(&mut self, ui: &mut Ui, parts: &DictionaryParts, book: &Book, win: Rect, acts: &mut Vec<Act>) {
        let (look, ctx) = (parts.look, ui.ctx().clone());
        let at = |x: f32, y: f32| win.min + vec2(x, y);
        let title = Rect::from_min_size(at(PAD, 15.0), vec2(WIDTH - 5.0 * PAD, size::BUTTON_HEIGHT));
        part(ui, "title", title, Layout::left_to_right(Align::Center)).label(RichText::new("My dictionary").size(text::TITLE).color(look.text));
        let line = Rect::from_min_size(at(PAD, 51.0), vec2(WIDTH - 2.0 * PAD, 16.0));
        let says = RichText::new("These words are never marked as misspelt, in any app.").size(text::NOTE).color(look.dim);
        part(ui, "line", line, Layout::left_to_right(Align::Center)).label(says);
        let cross = Rect::from_center_size(at(WIDTH - 26.0, 34.0), vec2(crate::ui::ROUND_BUTTON, crate::ui::ROUND_BUTTON));

        let free = !locked(book);
        let full = book.words().len() >= MAX_WORDS;
        let width = {
            let font = ui_font(ui.style(), text::BODY);
            ui.painter().layout_no_wrap("Add a word".into(), font, look.text).size().x + 2.0 * space::XL
        };
        let field = Rect::from_min_max(at(PAD, FIELDS), at(WIDTH - PAD - width - space::S, FIELDS + size::FIELD_HEIGHT));
        let mut fui = part(ui, "find", field, Layout::top_down(Align::Min));
        fui.spacing_mut().interact_size.y = size::FIELD_HEIGHT - 2.0 * space::XS;
        let was = self.find.clone();
        let find = fui.add_enabled_ui(free, |ui| {
            crate::ui::search_field_painted(ui, look, "dictionary", &mut self.find, "Find a word", crate::ui::view_bar::search_icon)
        });
        let find = find.inner;
        self.find_id = Some(find.id);
        (parts.target)(&ctx, "dict:find", find.rect);
        if self.opening && free {
            find.request_focus();
        }
        if was != self.find {
            // Nothing that is chosen can be hidden by what is found.
            self.end_choice();
            self.show = None;
            ctx.request_repaint();
        }
        // After the field, so that Tab goes from the field to it; and exactly as high as its frame.
        let high = fui.min_rect().height();
        let button = Rect::from_min_size(at(WIDTH - PAD - width, FIELDS), vec2(width, high));
        let mut bui = part(ui, "add", button, Layout::right_to_left(Align::Center));
        let add = bui.add_enabled(free && !full, secondary_button(look, "Add a word").exact_height(high).min_size(vec2(width, high)));
        let add = if full { add.on_disabled_hover_text(FULL) } else { add };
        (parts.target)(&ctx, "dict:add", add.rect);
        if add.clicked() {
            acts.push(Act::Add);
        }
        let x = crate::ui::close_button(&mut part(ui, "close", cross, Layout::top_down(Align::Min)), look, "Close My dictionary");
        (parts.target)(&ctx, "dict:close", x.rect);
        if x.clicked() {
            acts.push(Act::Close);
        }
    }

    /// The words can't be shown: why, and what helps.
    fn no_list(&self, ui: &mut Ui, parts: &DictionaryParts, book: &Book, win: Rect, acts: &mut Vec<Act>) {
        let waiting = book.words().len();
        let waits = match waiting {
            0 => String::new(),
            1 => " 1 word you added waits in this browser until then.".into(),
            n => format!(" {} you added wait in this browser until then.", count(n)),
        };
        let (heading, line, button): (&str, String, Option<(&str, Act)>) = match book.kept() {
            Kept::Unread if book.damaged() => (
                "Your dictionary could not be read",
                "The file with your words is damaged. You can start with an empty dictionary: the damaged file is kept on the server, next to the \
                 new one, so its words may still be saved from it."
                    .into(),
                Some(("Start a new dictionary", Act::StartNew)),
            ),
            Kept::Unread => (
                "Your dictionary could not be read",
                format!("Nothing in it was changed. You can add or remove words when it can be read again.{waits}"),
                Some(("Try again", Act::TryAgain)),
            ),
            Kept::SomeoneElse => (
                "Someone else is signed in now",
                "Your dictionary was not changed. Load this page again to see the words of the person who is signed in.".into(),
                None,
            ),
            _ => {
                // An answer does not redraw the window by itself.
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                ("Reading your words\u{2026}", String::new(), None)
            }
        };
        self.page(ui, parts, win, FIELDS + 40.0, heading, &line, button, if book.damaged() { "dict:start-new" } else { "dict:retry" }, acts);
    }

    fn empty(&self, ui: &mut Ui, parts: &DictionaryParts, win: Rect, below: f32, acts: &mut Vec<Act>) {
        let line = "Choose \u{201c}Add a word\u{201d}, or \u{201c}Add to dictionary\u{201d} on a marked word in your text.";
        self.page(ui, parts, win, below, "No words yet", line, Some(("Import a list\u{2026}", Act::Import)), "dict:import", acts);
    }

    /// Words in the middle of what is left of the window under `top`.
    #[allow(clippy::too_many_arguments, reason = "the parts of one page")]
    fn page(
        &self,
        ui: &mut Ui,
        parts: &DictionaryParts,
        win: Rect,
        top: f32,
        heading: &str,
        line: &str,
        button: Option<(&str, Act)>,
        name: &str,
        acts: &mut Vec<Act>,
    ) {
        let room = Rect::from_min_max(win.min + vec2(2.0 * PAD, top), win.max - vec2(2.0 * PAD, 0.0));
        let y = room.top() + (room.height() - 150.0).max(0.0) / 2.0;
        let mut pui = part(ui, "page", Rect::from_min_max(pos2(room.left(), y), room.max), Layout::top_down(Align::Center));
        let labels: Vec<(&str, bool)> = button.iter().map(|(l, _)| (*l, false)).collect();
        let drawn = crate::ui::status_page(&mut pui, parts.look, None, heading, line, &labels);
        if let (Some(r), Some((_, act))) = (drawn.first(), button) {
            (parts.target)(ui.ctx(), name, r.rect);
            if r.clicked() {
                acts.push(act);
            }
        }
    }

    /// The number of words with the order and the menu, or the bar of what is chosen; the list under it.
    fn words(&mut self, ui: &mut Ui, parts: &DictionaryParts, book: &Book, win: Rect, acts: &mut Vec<Act>) {
        let ctx = ui.ctx().clone();
        let head = Rect::from_min_size(win.min + vec2(ROW_PAD, COUNT), vec2(WIDTH - 2.0 * ROW_PAD, SELECTION_BAR_H));
        if self.choosing {
            let mut sui = part(ui, "chosen", head, Layout::top_down(Align::Min));
            let words = format!("{} selected", thousands(self.picked.len() as u64));
            let actions = [SelectionAction::plain("Remove", !self.picked.is_empty()), SelectionAction::plain("Cancel", true)];
            let (_, drawn) = crate::ui::selection_bar(&mut sui, parts.look, &words, &actions);
            for (r, (name, act)) in drawn.iter().zip([("dict:chosen-remove", Act::RemoveChosen), ("dict:chosen-cancel", Act::EndChoice)]) {
                (parts.target)(&ctx, name, r.rect);
                if r.clicked() {
                    acts.push(act);
                }
            }
        } else {
            self.head(ui, parts, book, head, acts);
        }
        let look = parts.look;
        let ds = if look.dialog == Look::DARK.dialog { crate::deep_space::DARK } else { crate::deep_space::LIGHT };
        ui.painter().hline(win.x_range(), win.top() + LIST - 5.0, Stroke::new(1.0, crate::ui::rgb(ds.line)));
        let top = self.new_word(ui, parts, book, win, acts);
        let bottom = self.state(ui, parts, book, win, acts);
        self.floor = bottom - win.top();
        if self.list.items.is_empty() {
            let found = word_lists::split(&self.find);
            let label = match found.words.as_slice() {
                [w] => format!("Add {}", quoted(w)),
                l => format!("Add {}", count(l.len())),
            };
            let can = !found.words.is_empty() && book.words().len() < MAX_WORDS && self.line.is_none();
            let heading = format!("{} is not in your dictionary", quoted(self.find.trim()));
            self.page(ui, parts, win, top, &heading, "", can.then_some((label.as_str(), Act::AddFound)), "dict:add-found", acts);
            self.seen.clear();
        } else {
            let area = Rect::from_min_max(pos2(win.left(), win.top() + top), pos2(win.right() - space::XS, bottom));
            self.rows(ui, parts, book.words().len() >= MAX_WORDS, [area, win], acts);
        }
    }

    fn head(&self, ui: &mut Ui, parts: &DictionaryParts, book: &Book, head: Rect, acts: &mut Vec<Act>) {
        let (look, ctx) = (parts.look, ui.ctx().clone());
        let all = book.words().len();
        let words = if self.find.trim().is_empty() { count(all) } else { format!("{} of {}", thousands(self.list.shown as u64), count(all)) };
        let left = Rect::from_min_max(head.min + vec2(PAD - ROW_PAD, 0.0), head.max);
        part(ui, "count", left, Layout::left_to_right(Align::Center)).label(RichText::new(words).size(text::NOTE).color(look.dim));
        let mut right = part(ui, "order", head, Layout::right_to_left(Align::Center));
        right.spacing_mut().item_spacing.x = space::XS;
        let more = crate::ui::more_button(&mut right, look, "More");
        (parts.target)(&ctx, "dict:more", more.rect);
        crate::ui::menu_below(&right, &more, None, |ui| {
            crate::ui::menu_style(ui, look, 220.0);
            let rows = [
                ("Select words", Act::Choose, "dict:choose"),
                ("Import\u{2026}", Act::Import, "dict:import"),
                ("Export\u{2026}", Act::Export, "dict:export"),
            ];
            for (label, act, name) in rows {
                let r = crate::ui::menu_row(ui, look, None, label, "", true);
                (parts.target)(ui.ctx(), name, r.rect);
                if r.clicked() {
                    acts.push(act);
                }
            }
        });
        let orders = ["A to Z", "Newest first"];
        let button = Dropdown::quiet(look, orders[usize::from(self.newest)]).colour(look.accent);
        let sort = right.add(button);
        (parts.target)(&ctx, "dict:sort", sort.rect);
        crate::ui::menu_below(&right, &sort, None, |ui| {
            ui.set_min_width(160.0);
            let choices = orders.iter().enumerate().map(|(i, l)| MenuChoice::new(l, "", (i == 1) == self.newest)).collect();
            for (i, r) in crate::ui::menu_choices(ui, look, choices).iter().enumerate() {
                (parts.target)(ui.ctx(), ["dict:sort-az", "dict:sort-newest"][i], r.rect);
                if r.clicked() {
                    acts.push(Act::Newest(i == 1));
                }
            }
        });
    }

    /// "Add a word": its line stays above the list, so it is always in sight. Gives where the list begins.
    fn new_word(&mut self, ui: &mut Ui, parts: &DictionaryParts, book: &Book, win: Rect, acts: &mut Vec<Act>) -> f32 {
        if !self.line.as_ref().is_some_and(|l| l.of == LineOf::Add) {
            return LIST;
        }
        let row = Rect::from_min_size(win.min + vec2(0.0, LIST), vec2(WIDTH, ROW));
        self.line_ui(ui, parts, book.words().len() >= MAX_WORDS, row, acts);
        LIST + ROW + if self.why(ui, parts, row) { ROW } else { 0.0 }
    }

    /// The line somebody types a word in.
    fn line_ui(&mut self, ui: &mut Ui, parts: &DictionaryParts, full: bool, row: Rect, acts: &mut Vec<Act>) {
        let (look, ctx) = (parts.look, ui.ctx().clone());
        let Some(line) = &mut self.line else { return };
        let label = match (&line.of, word_lists::split(&line.text).words.len()) {
            (LineOf::Edit(..), _) => "Save".to_string(),
            (LineOf::Add, n) if n > 1 => format!("Add {}", count(n)),
            _ => "Add".into(),
        };
        let inner = Rect::from_min_max(row.min + vec2(PAD, 2.0), row.max - vec2(PAD, 2.0));
        let mut bui = part(ui, "line buttons", inner, Layout::right_to_left(Align::Center));
        bui.spacing_mut().item_spacing.x = space::S;
        let can = !full || matches!(line.of, LineOf::Edit(..));
        let save = bui.add_enabled(can, secondary_button(look, &label).exact_height(inner.height()).min_size(vec2(64.0, inner.height())));
        let save = if can { save } else { save.on_disabled_hover_text(FULL) };
        let cancel = bui.add(text_button(look, "Cancel").exact_height(inner.height()).min_size(vec2(64.0, inner.height())));
        for (name, r, act) in [("dict:save", &save, Act::Save), ("dict:cancel", &cancel, Act::Cancel)] {
            (parts.target)(&ctx, name, r.rect);
            if r.clicked() {
                acts.push(act);
            }
        }
        let field = Rect::from_min_max(inner.min, pos2(cancel.rect.left() - space::S, inner.bottom()));
        let was = line.text.clone();
        let hint = if line.of == LineOf::Add { "A new word" } else { "" };
        let r = crate::ui::line_field_at(ui, look, field, &mut WindowField(&mut line.text), line.id, text::BODY, hint);
        (parts.target)(&ctx, "dict:line", r.rect);
        if was != line.text {
            line.why = None;
        }
    }

    /// Why a word was not taken, in a line under it.
    fn why(&self, ui: &Ui, parts: &DictionaryParts, row: Rect) -> bool {
        let Some(why) = self.line.as_ref().and_then(|l| l.why.as_ref()) else { return false };
        let font = ui_font(ui.style(), text::NOTE);
        let (words, _) = one_line(ui.painter(), why, font, parts.look.danger, WIDTH - 2.0 * PAD);
        let y = row.bottom() + ROW / 2.0 - words.size().y / 2.0;
        ui.painter().galley(pos2(row.left() + PAD, y), words, parts.look.danger);
        true
    }

    /// One line at the bottom while the words are not on the account. Gives where the list ends.
    fn state(&self, ui: &mut Ui, parts: &DictionaryParts, book: &Book, win: Rect, acts: &mut Vec<Act>) -> f32 {
        let look = parts.look;
        let waits = match (book.pending(), book.unsent()) {
            (false, _) => "",
            (_, true) => " Your last changes are waiting to be sent: keep this page open.",
            _ => " The words you added are waiting in this browser.",
        };
        let says = match (book.kept(), book.error()) {
            (Kept::SignedOut, _) if !book.keeps() => "You are not signed in, so these words are lost when you close this page.".to_string(),
            (Kept::SignedOut, _) => format!("You are not signed in any more.{waits}"),
            (_, Some(why)) => format!("{}{waits}", sentence(why)),
            _ => return win.bottom(),
        };
        let damaged = book.damaged();
        let says =
            if damaged { format!("The file with your words is damaged. Export your words before you start a new dictionary.{waits}") } else { says };
        // Those are up to four lines.
        let high = if damaged { 2.0 * ROW } else { ROW };
        let row = Rect::from_min_max(pos2(win.left() + PAD, win.bottom() - high - space::S), pos2(win.right() - PAD, win.bottom() - space::S));
        let mut sui = part(ui, "state", row, Layout::right_to_left(Align::Center));
        if damaged {
            let r = sui.add(text_button(look, "Start a new dictionary"));
            (parts.target)(ui.ctx(), "dict:start-new", r.rect);
            if r.clicked() {
                acts.push(Act::StartNew);
            }
        } else if book.error().is_some() {
            let r = sui.add(text_button(look, "Try again"));
            (parts.target)(ui.ctx(), "dict:retry", r.rect);
            if r.clicked() {
                acts.push(Act::TryAgain);
            }
        }
        let room = sui.available_width();
        sui.allocate_ui_with_layout(vec2(room, row.height()), Layout::left_to_right(Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(says).size(text::NOTE).color(look.dim)).wrap());
        });
        row.top() - space::XS
    }

    /// The words, only those in sight.
    fn rows(&mut self, ui: &mut Ui, parts: &DictionaryParts, full: bool, [area, win]: [Rect; 2], acts: &mut Vec<Act>) {
        let mut lui = part(ui, "list", area, Layout::top_down(Align::Min));
        // The keyboard can be on the list as a whole.
        lui.interact(area, list_id(), Sense::focusable_noninteractive());
        let on = self.line.as_ref().and_then(Line::word).and_then(|(k, _)| self.list.find(k));
        let why = self.line.as_ref().filter(|_| on.is_some()).is_some_and(|l| l.why.is_some());
        // Below the line somebody types in there may be a reason.
        let y_of = |i: usize| (i + usize::from(why && on.is_some_and(|o| i > o))) as f32 * ROW;
        let bar = ui.ctx().data(|d| d.get_temp::<Rect>(bar_id())).map_or(BAR, |r| r.height());
        let covered = if self.bar.is_some() { bar + space::L + space::S } else { 0.0 };
        let tall = y_of(self.list.items.len()) + space::S + covered;
        // egui's fade at the lower edge would paint over the window's round corners.
        lui.spacing_mut().scroll.fade.strength = 0.0;
        // So would the track of the scroll bar.
        let window = std::mem::replace(&mut lui.visuals_mut().window_fill, Color32::TRANSPARENT);
        let scroll = egui::ScrollArea::vertical().id_salt("dictionary").auto_shrink([false, false]).animated(false);
        crate::ui::dialog_scroll(&mut lui, scroll, |ui| {
            ui.visuals_mut().window_fill = window;
            let top = ui.max_rect().top();
            let clip = ui.clip_rect();
            ui.allocate_rect(Rect::from_min_size(ui.max_rect().min, vec2(ui.available_width(), tall)), Sense::hover());
            let row_at = |i: usize| Rect::from_min_size(pos2(win.left(), top + y_of(i)), vec2(WIDTH, ROW));
            if let Some(i) = self.show.take().and_then(|k| self.list.find(&k)) {
                let mut r = row_at(i);
                if on == Some(i) || i + 1 == self.list.items.len() {
                    r.max.y += ROW;
                }
                r.max.y += covered;
                ui.scroll_to_rect(r, None);
            }
            let first = (((clip.top() - top) / ROW).floor().max(1.0) as usize).saturating_sub(1);
            let last = (((clip.bottom() - top) / ROW).ceil().max(0.0) as usize).min(self.list.items.len());
            let mut seen = BTreeSet::new();
            for i in first..last {
                let row = row_at(i);
                if on == Some(i) || !row.intersects(clip) {
                    continue;
                }
                if row.center().y > clip.top() && row.center().y < clip.bottom() - covered {
                    seen.extend(self.list.at(i).map(|r| r.key.clone()));
                }
                self.row(ui, parts, i, row, acts);
            }
            self.seen = seen;
            // Also when it is scrolled away: what is typed must still arrive.
            if let Some(i) = on {
                self.seen.extend(self.list.at(i).map(|r| r.key.clone()));
                acts.extend(self.typed_row(ui, parts, full, row_at(i)));
            }
        });
        (parts.target)(ui.ctx(), "dict:list", area);
    }

    fn typed_row(&mut self, ui: &mut Ui, parts: &DictionaryParts, full: bool, row: Rect) -> Vec<Act> {
        let mut acts = Vec::new();
        self.line_ui(ui, parts, full, row, &mut acts);
        self.why(ui, parts, row);
        acts
    }

    fn row(&mut self, ui: &mut Ui, parts: &DictionaryParts, i: usize, row: Rect, acts: &mut Vec<Act>) {
        let look = parts.look;
        let left = row.left() + PAD;
        let Some(word) = self.list.at(i) else {
            let at = pos2(left, row.center().y + space::XS);
            ui.painter().text(at, egui::Align2::LEFT_CENTER, "Earlier", crate::header::bold(ui.ctx(), text::NOTE), look.dim);
            return;
        };
        let (k, says) = (word.key.clone(), word.text.clone());
        let day = day_words(&word.added).filter(|_| self.newest);
        let fill = Rect::from_min_max(pos2(row.left() + ROW_PAD, row.top()), pos2(row.right() - ROW_PAD, row.bottom()));
        let r = ui.interact(fill, Id::unique(("starbase_dictionary_row", &k)), Sense::CLICK);
        (parts.target)(ui.ctx(), &format!("dict:row:{says}"), fill);
        let picked = self.picked.contains(&k);
        let on = if self.choosing { picked } else { self.mark.as_ref() == Some(&k) };
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, true, on, &says));
        let over = ui.rect_contains_pointer(fill) && !self.covers(ui);
        let colour = if on { look.selected } else { look.hover };
        if on || over {
            ui.painter().rect_filled(fill, CornerRadius::same(radius::FIELD), colour);
        }
        let mut end = row.right() - PAD;
        if self.choosing {
            let mut tick =
                part(ui, &format!("tick {k}"), Rect::from_min_size(pos2(left, row.top()), vec2(TICKED, ROW)), Layout::left_to_right(Align::Center));
            let mut ticked = picked;
            let t = crate::ui::tick_box(&mut tick, look, &mut ticked, "");
            t.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, picked, format!("Select {says}")));
            if t.clicked() {
                acts.push(Act::Tick(k.clone()));
            }
        } else if over {
            for (name, does, act) in [("delete", "Remove", Act::Remove([k.clone()].into())), ("edit", "Edit", Act::Edit(k.clone()))] {
                let at = Rect::from_center_size(pos2(end - 10.0, row.center().y), vec2(ROW - 4.0, ROW - 4.0));
                let mut bui = part(ui, &format!("{does} {k}"), at, Layout::top_down(Align::Min));
                let b = round_button(&mut bui, look, ROW - 4.0, &format!("{does} {says}"), |_, _, _| {});
                if let Some(img) = (parts.icon)(name, look.text) {
                    img.paint_at(ui, Rect::from_center_size(at.center(), vec2(18.0, 18.0)));
                }
                (parts.target)(ui.ctx(), &format!("dict:{name}:{says}"), b.rect);
                let now = ui.input(|i| i.time);
                // The second click of a double-click is on the word that came up in the place of the removed one.
                let again = name == "delete" && self.binned.is_some_and(|t| now - t < ui.options(|o| o.input_options.max_double_click_delay));
                if b.clicked() && name == "delete" {
                    self.binned = Some(now);
                }
                if b.clicked() && !again {
                    // It is under the pointer, so it is in sight.
                    self.seen.insert(k.clone());
                    acts.push(act);
                }
                end -= ROW - 5.0;
            }
        } else if let Some(day) = day {
            let day = ui.painter().layout_no_wrap(day, ui_font(ui.style(), text::NOTE), look.dim);
            let at = pos2(end - day.size().x, row.center().y - day.size().y / 2.0);
            end = at.x;
            ui.painter().galley(at, day, look.dim);
        }
        let from = if self.choosing { left + TICKED } else { left };
        let (words, cut) = one_line(ui.painter(), &says, ui_font(ui.style(), text::BODY), look.text, end - from - space::S);
        ui.painter().galley(pos2(from, row.center().y - words.size().y / 2.0), words, look.text);
        if r.double_clicked() && !self.choosing {
            acts.push(Act::Edit(k));
        } else if r.clicked() {
            acts.push(Act::Click(k, ui.input(|i| i.modifiers)));
        }
        if cut {
            r.on_hover_text(says);
        }
    }

    /// The bar at the bottom, or the space round it, lies over the list where the pointer is.
    fn covers(&self, ui: &Ui) -> bool {
        let bar = ui.ctx().data(|d| d.get_temp::<Rect>(bar_id()));
        self.bar.is_some() && bar.is_some_and(|b| ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| p.y >= b.top() - space::S))
    }

    /// "Removed 3 words · Undo", inside the window.
    fn message(&mut self, ui: &mut Ui, parts: &DictionaryParts, win: Rect, acts: &mut Vec<Act>) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let Some(bar) = self.bar.as_mut().filter(|b| b.until > now) else {
            self.bar = None;
            return;
        };
        let width = WIDTH - 2.0 * PAD;
        let floor = win.top() + self.floor;
        // As high as it was: long words take two lines.
        let last = ctx.data(|d| d.get_temp::<Rect>(bar_id())).map_or(BAR, |r| r.height());
        let at = Rect::from_min_size(pos2(win.left() + PAD, floor - space::L - last), vec2(width, last));
        // The list ends above it: no half words below it, and nothing there can be clicked.
        let strip = Rect::from_min_max(pos2(win.left(), at.top() - space::S), pos2(win.right(), floor));
        let r = if floor < win.bottom() { 0 } else { DIALOG_RADIUS };
        let round = CornerRadius { sw: r, se: r, ..CornerRadius::ZERO };
        ui.painter().rect_filled(strip, round, parts.look.dialog);
        let under = ui.interact(strip, bar_id(), Sense::click());
        let mut bui = part(ui, "bar", at, Layout::top_down(Align::Min));
        let out = crate::ui::message_bar::message_bar_in(&mut bui, parts.look, width, &bar.text, bar.action.as_deref());
        if let Some(r) = out.bar {
            if (r.height() - last).abs() > 0.5 {
                ctx.request_repaint();
            }
            ctx.data_mut(|d| d.insert_temp(bar_id(), r));
            (parts.target)(&ctx, "dict:bar", r);
        }
        if under.contains_pointer() {
            bar.until = bar.until.max(now + 1.0);
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((bar.until - now).clamp(0.05, 1.0)));
        if let Some(r) = out.action {
            (parts.target)(&ctx, "dict:undo", r);
        }
        if out.action_clicked {
            acts.extend(self.bar_undo.map(Act::Undo));
        } else if out.closed {
            self.bar = None;
        }
    }
}

fn bar_id() -> Id {
    Id::unique("starbase_dictionary_bar")
}
