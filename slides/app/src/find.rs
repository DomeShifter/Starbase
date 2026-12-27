//! The Find bar of Slides (card 645): the shared strip under the toolbar (`starbase_design::ui::FindBar`),
//! as in Sheets. This file says what is found, shows the slide with the words on it and does the
//! Replace; DeckCraft paints the marks (`findmarks`). What is found is only marked, never selected: a
//! key pressed after the strip has closed must not change the box the words are in.

use std::sync::Arc;

use deckcraft_engine::{Selection, Target};
use deckcraft_model::{Paragraph, Presentation, Shape, ShapeId, ShapeKind, Slide, find_shape};
use deckcraft_ui_egui::findmarks::{FindMark, FindMarks};
use deckcraft_ui_egui::{SlideApp, ViewMode};
use egui::{Event, Key, Modifiers, Ui};
use serde_json::{Value, json};
use starbase_design::ui::{FindBar, FindBarIcons, FindBarParts, FindKeys, Look};

/// An edit is counted again after this pause.
const PAUSE: f64 = 0.4;
/// With more slides than this the letters typed wait for that pause too: 300 full slides took 0.1 to 0.2 s a letter.
const MANY: usize = 100;
/// DeckCraft's notes box.
const NOTES_BOX: &str = "notes_edit";

#[derive(Default)]
pub struct Find {
    strip: FindBar,
    match_case: bool,
    whole: bool,
    found: Option<Found>,
    /// When the last letter came that waits to be searched for ([`MANY`]).
    typed: Option<f64>,
    /// The match on the screen. Replace changes that one and no other.
    shown: Option<Hit>,
    /// The one that was shown when the strip closed.
    last: Option<Hit>,
    /// Scroll to it.
    reveal: bool,
    /// What the last Replace did, and the presentation it is true of.
    said: String,
    said_of: Option<Arc<Presentation>>,
    /// The presentation as the last Replace, or its Undo in the strip, left it.
    step: Option<Arc<Presentation>>,
    /// The file the strip was opened in, and its document.
    file: Option<(Option<String>, u64)>,
    /// The strip opened the notes, which were closed.
    opened_notes: bool,
    /// What is selected while a match is shown: nothing.
    resting: Option<Selection>,
}

/// A match and the text that was there when it was counted.
#[derive(Clone, Debug, PartialEq)]
struct Hit {
    mark: FindMark,
    text: String,
}

struct Found {
    wish: String,
    doc: Arc<Presentation>,
    /// When the presentation was first seen changed since.
    stale: Option<f64>,
    /// In the order of the slides; the notes come last on each.
    hits: Vec<Hit>,
    /// Too long or otherwise refused by DeckCraft.
    error: Option<String>,
}

/// Where in the presentation: slide, box in its order, cell, paragraph, character.
type At = (usize, usize, Option<(usize, usize)>, usize, usize);

/// What the window around it says in this frame.
pub struct Around<'a> {
    pub look: &'a Look,
    /// The file on the server, when there is one.
    pub file: Option<String>,
    pub can_replace: bool,
    /// A dialog has the keyboard.
    pub covered: bool,
    /// There are no slides to search: a show, version history, the File view, a file that isn't there.
    pub away: bool,
}

fn body(slide: &Slide, shape: Option<ShapeId>, cell: Option<(usize, usize)>) -> Option<&deckcraft_model::TextBody> {
    let Some(id) = shape else { return Some(&slide.notes) };
    let sh = find_shape(&slide.shapes, id)?;
    match (cell, &sh.kind) {
        (Some((r, c)), ShapeKind::Table(t)) => Some(&t.rows.get(r)?.cells.get(c)?.text),
        (Some(_), _) => None,
        (None, _) => sh.text.as_ref(),
    }
}

fn cut(p: &Paragraph, start: usize, end: usize) -> String {
    p.text().chars().skip(start).take(end.saturating_sub(start)).collect()
}

fn text_at(doc: &Presentation, m: &FindMark) -> Option<String> {
    let p = body(doc.slide(m.slide)?, m.shape, m.cell)?.paragraphs.get(m.para)?;
    Some(cut(p, m.start, m.end))
}

/// Its text is still what it was.
fn holds(doc: &Presentation, h: &Hit) -> bool {
    text_at(doc, &h.mark).is_some_and(|t| t == h.text)
}

/// Where a box stands among the slide's, groups included; the notes come after all.
fn rank(slide: &Slide, shape: Option<ShapeId>) -> usize {
    fn walk(shapes: &[Shape], id: ShapeId, n: &mut usize, depth: usize) -> bool {
        depth < 64
            && shapes.iter().any(|s| {
                *n += 1;
                s.id == id || walk(s.children(), id, n, depth + 1)
            })
    }
    let mut n = 0;
    match shape {
        Some(id) if walk(&slide.shapes, id, &mut n, 0) => n,
        _ => usize::MAX,
    }
}

/// In an object that isn't shown on the slide, in a group that isn't, or in a cell under a merged one.
fn unseen(doc: &Presentation, m: &FindMark) -> bool {
    fn walk(shapes: &[Shape], id: ShapeId, depth: usize) -> Option<bool> {
        let mut all = shapes.iter().filter(|_| depth < 64);
        all.find_map(|s| if s.id == id { Some(s.hidden) } else { walk(s.children(), id, depth + 1).map(|h| h || s.hidden) })
    }
    m.shape.zip(doc.slide(m.slide)).is_some_and(|(id, s)| {
        let cell = m.cell.zip(find_shape(&s.shapes, id)).and_then(|((r, c), sh)| match &sh.kind {
            ShapeKind::Table(t) => t.rows.get(r)?.cells.get(c),
            _ => None,
        });
        walk(&s.shapes, id, 0).unwrap_or(false) || cell.is_some_and(deckcraft_model::Cell::is_covered)
    })
}

fn place(doc: &Presentation, m: &FindMark) -> At {
    let slide = doc.slide_index(m.slide).unwrap_or(usize::MAX);
    (slide, doc.slides.get(slide).map_or(0, |s| rank(s, m.shape)), m.cell, m.para, m.start)
}

impl Find {
    /// Ctrl+F and Ctrl+H by another way: the menu, the menu search, DeckCraft's own window.
    pub fn open(&mut self, app: &SlideApp, replace: bool) {
        self.strip.open(replace);
        self.opened(app, true);
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.strip.open
    }

    /// One of its boxes or buttons has the keyboard.
    pub fn has_keyboard(&self) -> bool {
        self.strip.has_keyboard()
    }

    /// Closes the strip; the words stay for the next time.
    pub fn close(&mut self, app: &mut SlideApp, ctx: &egui::Context) {
        if self.strip.open {
            self.strip.close(ctx);
        }
        self.closed(app, ctx);
    }

    /// Puts back what the strip changed on the page.
    fn closed(&mut self, app: &mut SlideApp, ctx: &egui::Context) {
        if std::mem::take(&mut self.opened_notes) && !in_notes(ctx) {
            app.ui.notes = false;
        }
        self.last = self.shown.take();
        (self.found, self.typed, self.step) = (None, None, None);
        self.say(String::new(), None);
        app.find_marks = FindMarks::default();
    }

    fn say(&mut self, words: String, of: Option<Arc<Presentation>>) {
        (self.said, self.said_of) = (words, of);
    }

    /// The strip just opened: `words` = start with the selected ones.
    fn opened(&mut self, app: &SlideApp, words: bool) {
        self.found = None;
        // It goes on from the match that was shown, when nothing was clicked or selected since.
        self.shown = self.last.take().filter(|_| self.resting.is_some());
        self.say(String::new(), None);
        if let Some(t) = selected_words(app).filter(|_| words) {
            self.strip.find = t;
        }
    }

    /// The keys of the frame and the strip, right under the toolbar, before the slides read the keys.
    pub fn ui(&mut self, app: &mut SlideApp, ui: &mut Ui, with: Around<'_>) {
        let ctx = ui.ctx().clone();
        let ctrl_h = crate::emacs_keys::take_at(&ctx, Key::H);
        let uid = app.session.active().map(|d| d.uid).filter(|_| !with.away);
        let Some(uid) = uid else {
            if self.strip.open {
                self.close(app, &ctx);
            }
            (self.file, self.resting) = (None, None);
            return;
        };
        match &self.file {
            Some((file, was)) if *was == uid && *file == with.file => {}
            // The same file read again, or now saved on the server.
            Some((file, was)) if (file.is_some() && *file == with.file) || (*was == uid && file.is_none()) => {
                (self.found, self.shown, self.step, self.resting) = (None, None, None, None);
            }
            Some(_) => {
                self.close(app, &ctx);
                self.resting = None;
            }
            None => {}
        }
        self.file = Some((with.file.clone(), uid));
        self.strip.page_undo &= self.step.as_ref().is_some_and(|s| is_now(app, s));
        let asked = self.strip.keys(ui, FindKeys { covered: with.covered, can_replace: with.can_replace, page_f3: false, ctrl_h });
        if let Some(words) = asked.opened {
            self.opened(app, words);
        }
        if with.can_replace && asked.undo + asked.redo > 0 {
            for id in std::iter::repeat_n("edit.undo", asked.undo).chain(std::iter::repeat_n("edit.redo", asked.redo)) {
                if let Err(e) = app.run(id, json!({})) {
                    app.set_status(e);
                }
            }
            // An Undo brings the old selection back.
            self.rest(app, None);
            self.note_step(app);
        }
        if self.strip.open {
            self.strip_ui(app, ui, &with, asked.step);
        } else if asked.handed_over {
            self.closed(app, &ctx);
        }
        // In a dialog Enter is OK.
        if !with.covered {
            self.quiet_enter(app, &ctx);
        }
    }

    fn strip_ui(&mut self, app: &mut SlideApp, ui: &mut Ui, with: &Around<'_>, stepped: i32) {
        let ctx = ui.ctx().clone();
        self.count(app, &ctx, stepped != 0);
        if !self.still_shown(app) {
            self.shown = None;
        }
        if self.said_of.as_ref().is_some_and(|d| !is_now(app, d)) {
            self.say(String::new(), None);
        }
        let count = self.count_words();
        let icon = |name| crate::icons::icon(name, with.look.dim);
        let parts = FindBarParts {
            look: with.look,
            icons: FindBarIcons {
                up: icon("keyboard_arrow_up"),
                down: icon("keyboard_arrow_down"),
                replace: icon("find_replace"),
                options: icon("tune"),
                close: icon("close"),
            },
            count: &count,
            can_step: self.typed.is_some() || self.found.as_ref().is_some_and(|f| !f.hits.is_empty()),
            can_replace: with.can_replace,
            option_on: self.match_case || self.whole,
            said: &self.said.clone(),
            note: "",
        };
        let (match_case, whole) = (&mut self.match_case, &mut self.whole);
        let out = self.strip.show(ui, parts, |ui, _| {
            starbase_design::ui::form_style(ui, with.look, with.look.accent);
            ui.checkbox(match_case, "Match case");
            ui.checkbox(whole, "Whole words");
        });
        for (name, rect) in &out.parts {
            crate::shell::target(&ctx, name, *rect);
        }
        if !self.strip.open {
            return self.closed(app, &ctx);
        }
        let step = stepped + out.step;
        if out.words {
            self.say(String::new(), None);
            let many = app.session.active().is_some_and(|d| d.doc.slides.len() > MANY);
            if many && !self.strip.find.is_empty() {
                self.typed = Some(ctx.input(|i| i.time));
                (self.found, app.find_marks) = (None, FindMarks::default());
            } else {
                self.typed = None;
                self.go(app, &ctx, 0);
            }
        }
        if let Some(since) = self.typed {
            let left = PAUSE - (ctx.input(|i| i.time) - since);
            if out.replace || out.replace_all {
                // They count themselves, and Replace shows a match first.
                self.typed = None;
            } else if step != 0 || left <= 0.0 {
                self.typed = None;
                self.go(app, &ctx, 0);
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
        }
        if step != 0 {
            self.say(String::new(), None);
            self.go(app, &ctx, step);
        }
        // The rights can go while the strip is open.
        if with.can_replace && (out.replace || out.replace_all) {
            self.say(String::new(), None);
            if self.strip.find.is_empty() {
                self.say("Type something to find.".into(), None);
            } else if out.replace_all {
                self.replace_all(app, &ctx);
            } else {
                self.replace_one(app, &ctx);
            }
        }
        if out.words || step != 0 || out.replace || out.replace_all {
            // The count was drawn before.
            ctx.request_repaint();
        }
        self.mark(app);
    }

    /// After the slides had their keys.
    pub fn after_page(&mut self, ctx: &egui::Context) {
        self.strip.after_page(ctx);
    }

    /// "2 of 6", "2 of 4, in the notes": also where nothing can be seen on the slide.
    fn count_words(&self) -> String {
        if self.typed.is_some() {
            return String::new();
        }
        let Some(f) = &self.found else { return "0 of 0".into() };
        if let Some(e) = &f.error {
            return e.clone();
        }
        let n = f.hits.len();
        match self.shown.as_ref().and_then(|s| f.hits.iter().position(|h| h == s).map(|i| (i, s.mark))) {
            Some((i, m)) if m.shape.is_none() => format!("{} of {n}, in the notes", i + 1),
            Some((i, m)) if unseen(&f.doc, &m) => format!("{} of {n}, in a hidden object", i + 1),
            Some((i, _)) => format!("{} of {n}", i + 1),
            None if n == 0 => "0 of 0".into(),
            None => format!("{n} found"),
        }
    }

    fn wish(&self) -> Value {
        json!({"text": self.strip.find, "matchCase": self.match_case, "wholeWords": self.whole})
    }

    /// Counts the matches when the wish or the presentation is another one: at once for another wish, after
    /// a pause for an edit, or `now`.
    fn count(&mut self, app: &mut SlideApp, ctx: &egui::Context, now: bool) {
        if self.typed.is_some() && !now {
            return;
        }
        let Some(doc) = app.session.active().map(|d| d.doc.clone()) else { return };
        let ask = self.wish();
        let wish = ask.to_string();
        if let Some(f) = self.found.as_mut().filter(|f| f.wish == wish) {
            if Arc::ptr_eq(&f.doc, &doc) {
                return;
            }
            let time = ctx.input(|i| i.time);
            let since = *f.stale.get_or_insert(time);
            if !now && time - since < PAUSE {
                return ctx.request_repaint_after(std::time::Duration::from_secs_f64(PAUSE - (time - since)));
            }
        }
        let (mut hits, mut error) = (vec![], None);
        if !self.strip.find.is_empty() {
            match app.session.execute("text.find", &ask) {
                Ok(v) => hits = v.as_array().into_iter().flatten().filter_map(|v| hit(&doc, v)).collect(),
                Err(e) => error = Some(e.to_string()),
            }
        }
        self.found = Some(Found { wish, doc, stale: None, hits, error });
    }

    /// The match is the one on the screen and its text is what it was.
    fn still_shown(&self, app: &SlideApp) -> bool {
        self.shown.as_ref().zip(app.session.active()).is_some_and(|(s, d)| {
            app.ui.view == ViewMode::Normal
                && d.selection.target == Target::Slides
                && d.current_slide().is_some_and(|c| c.id == s.mark.slide)
                && holds(&d.doc, s)
                && self.found.as_ref().is_none_or(|f| !Arc::ptr_eq(&f.doc, &d.doc) || f.hits.contains(s))
        })
    }

    /// Where a search goes on from: the match shown, the caret, else the slide on the screen.
    fn from(&self, app: &SlideApp) -> At {
        let Some(d) = app.session.active() else { return At::default() };
        if let Some(s) = &self.shown {
            return place(&d.doc, &s.mark);
        }
        let slide = d.selection.slide;
        match (&d.selection.text, d.current_slide()) {
            (Some(t), Some(s)) if !t.notes => {
                let (from, _) = t.ordered();
                (slide, rank(s, Some(t.shape)), t.cell, from.0, from.1)
            }
            _ => (slide, 0, None, 0, 0),
        }
    }

    /// Shows a match: `by` 0 = the one here, else the next.
    fn go(&mut self, app: &mut SlideApp, ctx: &egui::Context, by: i32) {
        self.count(app, ctx, true);
        if !self.still_shown(app) {
            // Its place still says where to go on from, but not when the person has gone elsewhere.
            let here = app.session.active().and_then(|d| d.current_slide()).map(|s| s.id);
            self.shown = self.shown.take().filter(|s| Some(s.mark.slide) == here);
        }
        self.go_from(app, self.from(app), by);
    }

    fn go_from(&mut self, app: &mut SlideApp, from: At, by: i32) {
        let (Some(f), Some(doc)) = (&self.found, app.session.active().map(|d| d.doc.clone())) else { return };
        let i = f.hits.partition_point(|h| place(&doc, &h.mark) < from) as i64;
        let on_one = f.hits.get(i as usize).is_some_and(|h| self.shown.as_ref() == Some(h));
        let i = i + i64::from(by) - i64::from(by > 0 && !on_one);
        let Some(h) = f.hits.get(i.rem_euclid(f.hits.len().max(1) as i64) as usize).cloned() else {
            self.shown = None;
            return;
        };
        self.show(app, h);
    }

    /// Goes to the slide of a match; nothing on it is selected.
    fn show(&mut self, app: &mut SlideApp, h: Hit) {
        if app.ui.view != ViewMode::Normal
            && let Err(e) = app.run("view.normal", json!({}))
        {
            return app.set_status(e);
        }
        let slide = app.session.active().and_then(|d| d.doc.slide_index(h.mark.slide));
        self.rest(app, slide);
        if h.mark.shape.is_none() && !app.ui.notes {
            app.ui.notes = true;
            self.opened_notes = true;
        }
        self.reveal = true;
        self.shown = Some(h);
    }

    /// Leaves the text and the boxes that were selected, and the slide in the strip: with that selected
    /// Delete would remove the whole slide.
    fn rest(&mut self, app: &mut SlideApp, slide: Option<usize>) {
        let done = app.session.select(|_, sel| {
            sel.slide = slide.unwrap_or(sel.slide);
            sel.target = Target::Slides;
            (sel.text, sel.cells) = (None, None);
            sel.shapes.clear();
            sel.slides.clear();
        });
        if let Err(e) = done {
            app.set_status(e.to_string());
        }
        self.resting = app.session.active().map(|d| d.selection.clone());
    }

    /// With nothing selected Enter makes a new slide: not one that comes after a search, until something
    /// was clicked or another key moved the selection.
    fn quiet_enter(&mut self, app: &SlideApp, ctx: &egui::Context) {
        let same = self.resting.as_ref() == app.session.active().map(|d| &d.selection);
        let clicked = ctx.input(|i| i.pointer.any_pressed()) && !self.strip.has_keyboard();
        if !same || clicked {
            self.resting = None;
        }
        if self.resting.is_some() && ctx.memory(|m| m.focused()).is_none() {
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(
                        e,
                        Event::Key { key: Key::Enter, pressed: true, modifiers: Modifiers { ctrl: false, command: false, alt: false, .. }, .. }
                    )
                })
            });
        }
    }

    /// Ctrl+Z in the strip is the page's Undo until something else is edited.
    fn note_step(&mut self, app: &SlideApp) {
        self.step = app.session.active().map(|d| d.doc.clone());
        self.strip.page_undo = self.step.is_some();
    }

    /// Replaces the match that is shown and shows the next. When it isn't shown any more (somebody changed
    /// it, or the person went to another slide) this only shows one.
    fn replace_one(&mut self, app: &mut SlideApp, ctx: &egui::Context) {
        self.count(app, ctx, true);
        let shown = self.shown.clone().filter(|_| self.still_shown(app));
        let Some((s, d)) = shown.zip(app.session.active()) else { return self.go(app, ctx, 0) };
        let mut after = place(&d.doc, &s.mark);
        let mut ask = self.wish();
        ask["with"] = json!(self.strip.with);
        ask["at"] = json!({
            "slide": after.0, "shape": s.mark.shape.map(|i| i.0), "cell": s.mark.cell.map(|(r, c)| [r, c]), "para": s.mark.para, "start": s.mark.start,
        });
        self.strip.page_undo = false;
        if let Err(e) = app.run("text.replace", ask) {
            return self.say(e, None);
        }
        self.note_step(app);
        self.shown = None;
        self.count(app, ctx, true);
        // Behind the new words: they may have the old ones in them.
        after.4 += self.strip.with.chars().count();
        self.go_from(app, after, 0);
        if self.shown.is_none() {
            self.rest(app, None);
        }
    }

    fn replace_all(&mut self, app: &mut SlideApp, ctx: &egui::Context) {
        self.count(app, ctx, true);
        if self.found.as_ref().is_some_and(|f| f.hits.is_empty()) {
            return self.say(format!("No results for \"{}\".", self.strip.find), None);
        }
        let hidden = self.found.as_ref().map_or(0, |f| f.hits.iter().filter(|h| unseen(&f.doc, &h.mark)).count());
        let mut ask = self.wish();
        ask["with"] = json!(self.strip.with);
        self.strip.page_undo = false;
        match app.run("text.replace", ask) {
            Ok(v) => {
                let done = if self.strip.with.is_empty() { "removed" } else { "replaced" };
                self.rest(app, None);
                self.note_step(app);
                self.shown = None;
                let where_ = if hidden > 0 { format!(", {hidden} in hidden objects") } else { String::new() };
                self.say(format!("{} {done}{where_}.", v["replaced"].as_u64().unwrap_or(0)), self.step.clone());
                self.count(app, ctx, true);
            }
            Err(e) => self.say(e, None),
        }
    }

    /// The marks on the slide that is on the screen. One whose text has changed since waits for the count.
    fn mark(&mut self, app: &mut SlideApp) {
        let Some((d, f)) = app.session.active().zip(self.found.as_ref()) else { return };
        let here = d.current_slide().map(|s| s.id);
        let on: Vec<&Hit> = f.hits.iter().filter(|h| Some(h.mark.slide) == here && holds(&d.doc, h)).collect();
        let m = FindMarks {
            uid: d.uid,
            shown: self.shown.as_ref().and_then(|s| on.iter().position(|h| *h == s)),
            marks: on.iter().map(|h| h.mark).collect(),
            reveal: std::mem::take(&mut self.reveal) || app.find_marks.reveal,
            on_slide: std::mem::take(&mut app.find_marks.on_slide),
            in_notes: std::mem::take(&mut app.find_marks.in_notes),
        };
        app.find_marks = m;
    }

    /// For the test hook.
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
    pub fn state(&self, app: &SlideApp) -> Value {
        let rects = |marks: &[(usize, egui::Rect)]| -> Vec<Value> {
            marks
                .iter()
                .map(|(i, r)| json!({"shown": app.find_marks.shown == Some(*i), "rect": [r.left(), r.top(), r.right(), r.bottom()]}))
                .collect()
        };
        json!({
            "open": self.strip.open,
            "replace": self.strip.replace,
            "find": self.strip.find,
            "with": self.strip.with,
            "keyboard": self.strip.has_keyboard(),
            "count": self.count_words(),
            "said": self.said,
            "onSlide": rects(&app.find_marks.on_slide),
            "inNotes": rects(&app.find_marks.in_notes),
        })
    }
}

fn is_now(app: &SlideApp, doc: &Arc<Presentation>) -> bool {
    app.session.active().is_some_and(|d| Arc::ptr_eq(&d.doc, doc))
}

fn in_notes(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.has_focus(egui::Id::unique(NOTES_BOX)))
}

/// One answer of `text.find`.
fn hit(doc: &Presentation, v: &Value) -> Option<Hit> {
    let n = |v: &Value| v.as_u64().and_then(|n| usize::try_from(n).ok());
    let mark = FindMark {
        slide: doc.slides.get(n(&v["slide"])?)?.id,
        shape: v["shape"].as_u64().and_then(|i| u32::try_from(i).ok()).map(ShapeId),
        cell: n(&v["cell"][0]).zip(n(&v["cell"][1])),
        para: n(&v["para"])?,
        start: n(&v["start"])?,
        end: n(&v["end"])?,
    };
    Some(Hit { text: text_at(doc, &mark)?, mark })
}

/// What a search starts with: the words selected in a box or a cell. One line, and not longer than anybody
/// searches for.
fn selected_words(app: &SlideApp) -> Option<String> {
    let d = app.session.active()?;
    let t = d.selection.text.as_ref().filter(|t| !t.notes && d.selection.target == Target::Slides)?;
    let (a, b) = t.ordered();
    let p = body(d.current_slide()?, Some(t.shape), t.cell)?.paragraphs.get(a.0).filter(|_| a.0 == b.0)?;
    let words = cut(p, a.1, b.1);
    (!words.trim().is_empty() && !words.contains(['\n', '\r', '\u{b}']) && words.chars().count() <= 255).then_some(words)
}

#[cfg(test)]
#[path = "find_tests.rs"]
mod slides_find;
