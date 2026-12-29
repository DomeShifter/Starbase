//! What Drive's search box and the quick finder remember (card 348 H5).

use std::cell::Cell;
use std::collections::HashMap;
use std::time::Duration;

use egui::{RichText, Ui};
use serde_json::Value as Json;

use super::items::sentence;
use super::{Home, Reply, SEARCH_SHOWN, TEXT_ASK_MS, call_any};
use crate::store::Method;
use crate::{house, theme};

/// Home's state for searching. A late answer from the server is kept only while its words are
/// still the ones in the box, so `found` always belongs to `found_for`.
#[derive(Default)]
pub(super) struct SearchState {
    /// The words in the search box.
    pub(super) search: String,
    /// The words the selection was last checked against (input.rs).
    pub(super) selected_for: String,
    /// Alt+/ (search every command) and Ctrl+/ (keyboard shortcuts): commands.rs.
    pub(super) palette: starbase_cmdsearch::Palette,
    /// Files whose text holds the search words (id → snippet), for the search in `found_for`.
    pub(super) found: HashMap<String, String>,
    pub(super) found_for: String,
    /// How many folders and files the last search matched, before `SEARCH_SHOWN` cut it short.
    pub(super) search_matches: Cell<(usize, usize)>,
    /// The look inside the files for the words last asked for (`Home::asked`), part by part.
    inside: Look,
}

/// One question to the server: these words, in the files after `after`.
#[derive(Clone, Default)]
pub(super) struct Part {
    pub(super) words: String,
    pub(super) after: String,
}

#[derive(Default)]
struct Look {
    /// A question is out. There is one at a time: words typed meanwhile wait, and only the newest are sent.
    out: bool,
    /// Where to go on; None = the last part has come.
    next: Option<String>,
    /// How many files the server could not read.
    unread: u64,
    failed: Option<String>,
}

/// How far the look inside the files is, for the words in the search box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Inside<'a> {
    Looking,
    /// More matches than are shown: it goes on when a filter leaves fewer.
    Enough,
    Done,
    /// It came to the end, without this many files.
    Unread(u64),
    Failed(&'a str),
}

#[cfg(any(test, target_arch = "wasm32"))]
impl Inside<'_> {
    pub(super) fn name(self) -> &'static str {
        match self {
            Inside::Looking => "looking",
            Inside::Enough => "enough",
            Inside::Done => "done",
            Inside::Unread(_) => "unread",
            Inside::Failed(_) => "failed",
        }
    }
}

impl Home {
    /// Search also looks inside files: asks the server which files' text holds the words, part by part.
    pub(super) fn ask_text_matches(&mut self, ctx: &egui::Context) {
        let q = self.finder.search.trim().to_string();
        if q != self.asked {
            let look = !too_short(&q);
            if look {
                // Wait until the typing stops for a moment: one server search per pause, not per key.
                let now = gridcraft_ui_egui::monotonic_ms();
                if self.typed.0 != q {
                    self.typed = (q.clone(), now);
                }
                let waited = now - self.typed.1;
                if waited < TEXT_ASK_MS {
                    ctx.request_repaint_after(Duration::from_millis((TEXT_ASK_MS - waited).ceil() as u64));
                    return;
                }
                if self.finder.inside.out {
                    return;
                }
            }
            self.asked = q;
            self.finder.found.clear();
            self.finder.found_for.clear();
            self.listing_gen += 1;
            let out = self.finder.inside.out;
            self.finder.inside = Look { out, next: look.then(String::new), ..Default::default() };
        }
        let look = &mut self.finder.inside;
        if look.out || look.failed.is_some() {
            return;
        }
        let Some(after) = look.next.clone() else { return };
        if !after.is_empty() && enough(&self.finder.search_matches) {
            return;
        }
        look.out = true;
        let part = Part { words: self.asked.clone(), after };
        let url = format!("api/content-search?q={}&part=1&after={}", super::enc(&part.words), super::enc(&part.after));
        call_any(&self.store, &self.inbox, ctx, Method::Get, url, None, move |r| {
            let answer = r.map_err(|(_, why)| why).and_then(|b| serde_json::from_slice::<Json>(&b).map_err(|_| String::new()));
            Reply::Found(part, answer)
        });
    }

    /// An answer for other words than those in the box is dropped; the part is asked for again if they come back.
    pub(super) fn take_found(&mut self, ctx: &egui::Context, part: Part, answer: Result<Json, String>) {
        let f = &mut self.finder;
        f.inside.out = false;
        // The next question goes out in the next frame.
        ctx.request_repaint();
        if part.words != f.search.trim() {
            return;
        }
        let answer = answer.and_then(|v| if v["hits"].is_array() { Ok(v) } else { Err(String::new()) });
        let v = match answer {
            Ok(v) => v,
            Err(why) => {
                f.inside.failed = Some(why);
                return;
            }
        };
        // The first part takes the place of what an earlier look for these words found.
        if part.after.is_empty() {
            f.found.clear();
        }
        let hits = v["hits"].as_array().into_iter().flatten();
        f.found.extend(hits.filter_map(|h| Some((h["id"].as_str()?.to_string(), h["snippet"].as_str().unwrap_or("").to_string()))));
        f.found_for = part.words;
        f.inside.unread += v["unread"].as_u64().unwrap_or(0);
        // A server from before the parts answers everything at once, without `next`.
        f.inside.next = v["next"].as_str().filter(|next| **next > *part.after).map(str::to_string);
        self.listing_gen += 1;
    }

    pub(super) fn inside(&self) -> Inside<'_> {
        let (q, look) = (self.finder.search.trim(), &self.finder.inside);
        if too_short(q) {
            return Inside::Done;
        }
        if q != self.asked {
            return Inside::Looking;
        }
        match (&look.failed, &look.next) {
            (Some(why), _) => Inside::Failed(why),
            (None, Some(after)) if !after.is_empty() && !look.out && enough(&self.finder.search_matches) => Inside::Enough,
            (None, Some(_)) => Inside::Looking,
            (None, None) if look.unread > 0 => Inside::Unread(look.unread),
            (None, None) => Inside::Done,
        }
    }

    /// "Try again": goes on at the part that failed, or looks at all files again when some could not be read.
    fn look_again(&mut self, ctx: &egui::Context) {
        let look = &mut self.finder.inside;
        look.failed = None;
        if look.next.is_none() {
            look.next = Some(String::new());
            look.unread = 0;
        }
        ctx.request_repaint();
    }

    /// The empty page of a search that is not done, or could not look everywhere: it never says that nothing
    /// matches. False: it is done, and nothing does.
    pub(super) fn search_unfinished_page(&mut self, ui: &mut Ui) -> bool {
        let inside = self.inside();
        let Some((words, line)) = said(inside) else { return false };
        if inside == Inside::Looking {
            self.purge.empty_kind = Some("searching");
            house::empty_page(ui, "search", LOOKING, "", false, false);
            // A filter taken off or put on can start it again.
            ui.ctx().request_repaint_after(Duration::from_millis(250));
            return true;
        }
        self.purge.empty_kind = Some("search_failed");
        let icon = crate::icons::icon_in("search", theme::look().dim);
        let page = starbase_design::ui::error_page(ui, theme::look(), icon, &words, &line, None);
        for (n, r) in &page.targets {
            house::target(ui.ctx(), n, *r);
        }
        if page.buttons[0].clicked() {
            self.look_again(ui.ctx());
        }
        true
    }

    /// Under the results: the look inside the files goes on, or could not look everywhere. Targets
    /// `home:search_inside`, `home:search_again`.
    pub(super) fn search_inside_note(&mut self, ui: &mut Ui) {
        // The empty page has said it.
        if self.purge.empty_kind.is_some() {
            return;
        }
        let inside = self.inside();
        let Some((words, _)) = said(inside) else { return };
        ui.add_space(house::L);
        if inside == Inside::Looking {
            let r = ui.scope(|ui| house::status_line(ui, house::Status::Loading, &words)).response.rect;
            house::target(ui.ctx(), "home:search_inside", r);
            return;
        }
        // As high as the button from the start, so that the words stand in its middle.
        let size = egui::vec2(ui.available_width(), house::BUTTON_HEIGHT);
        ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let r = ui.label(RichText::new(format!("{words}.")).size(house::NOTE).color(theme::text_dim())).rect;
            house::target(ui.ctx(), "home:search_inside", r);
            let again = ui.add(house::link("Try again"));
            house::target(ui.ctx(), "home:search_again", again.rect);
            if again.clicked() {
                self.look_again(ui.ctx());
            }
        });
    }
}

const LOOKING: &str = "Looking inside your files\u{2026}";

/// What the page says of it: the words, and a line under them on the empty page. None: nothing to say.
fn said(inside: Inside<'_>) -> Option<(String, String)> {
    match inside {
        Inside::Looking => Some(("Still looking inside files\u{2026}".into(), String::new())),
        Inside::Enough | Inside::Done => None,
        Inside::Unread(n) => {
            Some((format!("Couldn\u{2019}t look inside {n} of your files"), "What you are looking for may be there. Try again in a moment.".into()))
        }
        Inside::Failed(why) => {
            let line = if why.is_empty() { "Try again in a moment.".into() } else { sentence(why) };
            Some(("Couldn\u{2019}t look inside your files".into(), line))
        }
    }
}

/// One letter is looked for in the names only.
fn too_short(words: &str) -> bool {
    words.chars().count() < 2
}

/// More files match than a page shows: looking further would change nothing on it.
fn enough(matches: &Cell<(usize, usize)>) -> bool {
    matches.get().1 > SEARCH_SHOWN
}
