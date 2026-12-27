//! "This is also…" (card 182 step 2): say that two People entries are the same person, even when
//! Photos never suggested it. A picker shows every other person and not-named group as faces,
//! most alike first (`GET api/photos/people/ID/alike`), with a name search; Merge asks first with
//! words that say exactly what happens, then the shared message bar offers Undo
//! (`POST api/photos/people/merge`, `POST api/photos/people/merges/ID/undo`).
//!
//! The named one always wins: picking Sam on a not-named group's page joins the group into Sam;
//! otherwise the pick joins the page's (or right-clicked card's) entry.
//!
//! Card 210: tiles tick and untick, so several can be merged at once (up to [`MAX_PICKS`]): one
//! call, one Undo. Merge goes at once (Undo after) unless a named person would lose their name:
//! then one pick opens the confirm dialog, several ask in the footer first (James 2026-12-03).

use egui::{Sense, Ui, vec2};
use serde_json::{Value as Json, json};

use super::super::albums::{self, Card};
use super::super::{Got, PhotoMode};
use super::fix::done_and_left;
use super::{one_line, pictures};
use crate::house;
use crate::store::{Backend, Method};
use crate::theme;
use starbase_design::ui::TileInput;

/// How long the "Merged … · Undo" bar stays (seconds).
const NOTE_SECS: f64 = 10.0;
/// A picker tile: width, face (narrow face), the name and count lines.
const TILE_W: f32 = 96.0;
const TILE_FACE: f32 = 64.0;
const TILE_FACE_NARROW: f32 = 48.0;
const LINE: f32 = 16.0;
/// The picker's width (dialog M) and its confirm's (dialog S); at 640 the window less 16.
const PICKER_W: f32 = 600.0;
const CONFIRM_W: f32 = 460.0;
/// Below this window width the picker drops its help line and uses the small faces.
const NARROW: f32 = 760.0;
/// The most tiles ticked at once (James 2026-12-03: 50 tiles, people or groups).
pub(super) const MAX_PICKS: usize = 50;

/// The picker, its confirm and the Undo bar.
#[derive(Default)]
pub(in crate::home) struct Merge {
    /// The entry "This is also…" was pressed for (its page, or a card's right-click).
    pub from: Option<Card>,
    pub query: String,
    /// Every other entry, most alike first; None while it loads.
    pub alike: Option<Vec<Card>>,
    /// The ticked entries' ids, in the order ticked.
    pub picks: Vec<String>,
    /// One pick: its confirm dialog shows while set.
    pub confirm: bool,
    /// Several picks with named people among them: the footer asks "… Their names will go."
    pub ask_names: bool,
    /// A short line after the footer's picked line ("Up to 50 at a time").
    pub hint: Option<String>,
    pub note: Option<Note>,
    /// The tile with the keyboard focus (its `people:pick:N` number), for the snapshot.
    pub focus: Option<usize>,
    /// This opening's number (from [`OPENINGS`]): the list's scroll id, so every opening starts at
    /// the top (verify 2026-12-03: a reopened picker kept the old scroll, the named row was hidden above).
    pub opens: u32,
}

/// A join question's answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Answer {
    None,
    Go,
    /// Cancel (picker: back to it) or Keep separate (naming).
    Alt,
    Close,
}

/// The message bar after a merge ("Merged 14 pictures into Sam · Undo") or an undo.
pub(in crate::home) struct Note {
    pub text: String,
    /// The merge record to undo (None: no Undo button).
    pub merge: Option<i64>,
    pub until: f64,
}

impl Merge {
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> Json {
        let (people, groups) = self.alike.as_deref().map(|a| filter(a, &self.query)).unwrap_or_default();
        let tiles: Vec<Json> = people
            .iter()
            .chain(&groups)
            .map(|c| json!({"id": c.id, "name": c.name, "count": c.count, "picked": self.picks.contains(&c.id)}))
            .collect();
        let picks = self.picked_cards();
        let names = self.from.as_ref().map(|f| plan(f, &picks)).map(|pl| names_line(&pl.going, pl.kept));
        json!({
            "open": self.from.is_some(),
            "from": self.from.as_ref().map(|c| c.id.clone()),
            "query": self.query,
            "loading": self.from.is_some() && self.alike.is_none(),
            "tiles": tiles,
            "people_tiles": people.len(),
            "picked": self.picks.last(),
            "picks": self.picks,
            "picks_named": picks.iter().filter(|c| named(c)).count(),
            "footer": self.footer().concat(),
            "merge_label": merge_label(self.picks.len()),
            "ask_names": self.ask_names,
            "names_line": names,
            "hint": self.hint,
            "can_merge": !self.picks.is_empty(),
            "confirm": self.confirm,
            "focus": self.focus,
            "note": self.note.as_ref().map(|n| n.text.clone()),
            "note_undo": self.note.as_ref().is_some_and(|n| n.merge.is_some()),
        })
    }

    fn close(&mut self) {
        self.from = None;
        self.alike = None;
        self.picks.clear();
        self.confirm = false;
        self.ask_names = false;
        self.hint = None;
        self.focus = None;
        self.query.clear();
    }

    /// A tile clicked: tick it, or untick it; the 51st tick is refused with a hint.
    pub(super) fn toggle(&mut self, id: &str) {
        self.hint = None;
        self.ask_names = false;
        if let Some(i) = self.picks.iter().position(|x| x == id) {
            self.picks.remove(i);
        } else if self.picks.len() >= MAX_PICKS {
            self.hint = Some(format!("Up to {MAX_PICKS} at a time"));
        } else {
            self.picks.push(id.to_string());
        }
    }

    /// The ticked entries still in the list, in the order ticked (search never hides them here).
    pub(super) fn picked_cards(&self) -> Vec<&Card> {
        let all = self.alike.as_deref().unwrap_or_default();
        self.picks.iter().filter_map(|id| all.iter().find(|c| &c.id == id)).collect()
    }

    /// The footer's note, `[before, bold, after]`.
    pub(super) fn footer(&self) -> [String; 3] {
        let mut f = picked_line(&self.picked_cards());
        if let Some(h) = &self.hint {
            f[2] = format!("{} · {h}", f[2]);
        }
        f
    }
}

fn named(c: &Card) -> bool {
    !c.name.trim().is_empty()
}

/// The picker's two lists for `query`, in the server's order (most alike first): the named
/// people whose name holds the query (any case), then the not-named entries, which hide while a
/// query is typed (they have no name to match).
pub(super) fn filter<'a>(alike: &'a [Card], query: &str) -> (Vec<&'a Card>, Vec<&'a Card>) {
    let q = query.trim().to_lowercase();
    let people = alike.iter().filter(|c| named(c) && c.name.to_lowercase().contains(&q)).collect();
    let groups = if q.is_empty() { alike.iter().filter(|c| !named(c)).collect() } else { Vec::new() };
    (people, groups)
}

/// Which way a merge goes: (moved, kept). The named one wins; otherwise the pick joins `from`.
pub(super) fn direction<'a>(from: &'a Card, pick: &'a Card) -> (&'a Card, &'a Card) {
    if !named(from) && named(pick) { (from, pick) } else { (pick, from) }
}

/// The picker's title: "Who else is Sam?" or, for a not-named group, "Who else is this person?".
pub(super) fn picker_title(from: &Card) -> String {
    if named(from) { format!("Who else is {}?", from.name) } else { "Who else is this person?".into() }
}

/// The picker's footer: what is picked and its size, `[before, bold, after]` ("Picked: ",
/// "Janice Hyde + 4 unnamed", " · 48 pictures"). The count adds up the tiles (a picture two of
/// them share counts twice; the Undo bar has the server's exact count).
pub(super) fn picked_line(picks: &[&Card]) -> [String; 3] {
    let total: u64 = picks.iter().map(|c| c.count).sum();
    let who = match picks {
        [] => return ["Pick who it is (pick as many as you like)".into(), String::new(), String::new()],
        [c] if named(c) => c.name.clone(),
        [_] => "Not named yet".into(),
        _ => {
            let names: Vec<&str> = picks.iter().filter(|c| named(c)).map(|c| c.name.as_str()).collect();
            let unnamed = picks.len() - names.len();
            let named_part = match names.as_slice() {
                [] => String::new(),
                [a] => (*a).to_string(),
                [a, b] => format!("{a}, {b}"),
                [a, b, rest @ ..] => format!("{a}, {b} + {} more named", rest.len()),
            };
            match (named_part.is_empty(), unnamed) {
                (true, u) => format!("{u} unnamed"),
                (false, 0) => named_part,
                (false, u) => format!("{named_part} + {u} unnamed"),
            }
        }
    };
    ["Picked: ".into(), who, format!(" · {}", pictures(total))]
}

/// The main button: "Merge", or "Merge 5" with five ticked (the page itself not counted).
/// Enter this frame.
fn enter_key(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.key_pressed(egui::Key::Enter))
}

/// What a screen reader says for a tile: "Janice Hyde, 44 pictures" / "Not named, 1 picture".
fn tile_label(c: &Card) -> String {
    let who = if named(c) { c.name.as_str() } else { "Not named" };
    format!("{who}, {}", pictures(c.count))
}

pub(super) fn merge_label(n: usize) -> String {
    if n >= 2 { format!("Merge {n}") } else { "Merge".into() }
}

/// What a merge of several does: the entry kept (the page when it is named, else the first named
/// pick, else the page), every other id joining it, and the named picks whose names go.
pub(super) struct Plan<'a> {
    pub kept: &'a Card,
    pub ids: Vec<String>,
    pub going: Vec<&'a Card>,
}

pub(super) fn plan<'a>(from: &'a Card, picks: &[&'a Card]) -> Plan<'a> {
    let kept = if named(from) { from } else { picks.iter().copied().find(|c| named(c)).unwrap_or(from) };
    let ids = std::iter::once(from).chain(picks.iter().copied()).filter(|c| c.id != kept.id).map(|c| c.id.clone()).collect();
    let going = picks.iter().copied().filter(|c| named(c) && c.id != kept.id).collect();
    Plan { kept, ids, going }
}

/// The footer's question when names go: "Pauline and Ellie Durant will become Janice Hyde.
/// Their names will go." (None when no name goes.)
pub(super) fn names_line(going: &[&Card], kept: &Card) -> Option<String> {
    let names: Vec<&str> = going.iter().map(|c| c.name.as_str()).collect();
    let who = match names.as_slice() {
        [] => return None,
        [a] => (*a).to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    let into = if named(kept) { kept.name.as_str() } else { "one person" };
    let theirs = if names.len() == 1 { "Their name will go." } else { "Their names will go." };
    Some(format!("{who} will become {into}. {theirs}"))
}

/// The Undo bar after merging several: "Merged 48 pictures (5 groups) into Janice Hyde".
pub(super) fn many_merged_words(pics: u64, joined: usize, kept: &str) -> String {
    let into = if kept.trim().is_empty() { "one group" } else { kept };
    format!("Merged {} ({}) into {into}", pictures(pics), starbase_design::ui::plural(joined as u64, "group", "groups"))
}

/// The confirm's title and words for joining `moved` into `kept`.
pub(super) fn confirm_words(moved: &Card, kept: &Card) -> (String, String) {
    let into = if named(kept) { kept.name.clone() } else { "this group".into() };
    let title = if named(kept) { format!("Merge into {into}?") } else { "Merge into one?".into() };
    let body = if named(moved) {
        format!("Join {}'s {} into {into}? The name {} goes. You can undo this.", moved.name, pictures(moved.count), moved.name)
    } else if named(kept) {
        format!("Join {} of this not-named group into {into}? You can undo this.", pictures(moved.count))
    } else {
        format!("Join {} of the other not-named group into this one? You can undo this.", pictures(moved.count))
    };
    (title, body)
}

/// The message bar's words after joining `moved` into `kept`.
pub(super) fn merged_words(moved: &Card, kept: &Card) -> String {
    let into = if named(kept) { kept.name.as_str() } else { "one group" };
    format!("Merged {} into {into}", pictures(moved.count))
}

/// Of the people joined into `name`, `n` stayed apart: another account calls them something else.
fn apart_words(n: u64, name: &str) -> String {
    let into = if name.is_empty() { "one group" } else { name };
    let left = if n == 1 {
        "1 was left as it is: someone else has given it another name.".to_string()
    } else {
        format!("{n} were left as they are: someone else has given them other names.")
    };
    format!("Merged the others into {into}. {left}")
}

/// Picker openings so far. Kept outside the merge state on purpose: leaving a person's page resets
/// that state, and a per-state counter then gave the next picker the scroll id (and so the scroll
/// position) of an earlier one (real input 2026-12-03: a wheel in one picker, then a picker opened
/// from another page started 128 px down with the named row hidden).
static OPENINGS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

impl PhotoMode {
    /// "This is also…" pressed for `c`: open the picker and ask for the entries most like it.
    pub(super) fn merge_open(&mut self, ctx: &egui::Context, store: &Backend, c: &Card) {
        let m = &mut self.alb.ppl.merge;
        m.close();
        m.from = Some(c.clone());
        m.opens = OPENINGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let id = c.id.clone();
        albums::get(ctx, store, &self.library_inbox, &format!("api/photos/people/{id}/alike"), move |v| Got::Alike(id, v));
    }

    pub(in crate::home) fn take_alike(&mut self, id: &str, v: &Json) {
        let m = &mut self.alb.ppl.merge;
        if m.from.as_ref().is_some_and(|c| c.id == id) {
            m.alike = Some(albums::cards(&json!({ "a": v }), "a").into_iter().filter(|c| c.id != id).collect());
            let before = m.picks.len();
            let all = m.alike.as_deref().unwrap_or_default();
            let kept: Vec<String> = m.picks.iter().filter(|p| all.iter().any(|c| &c.id == *p)).cloned().collect();
            m.picks = kept;
            if m.picks.len() < before {
                let gone = before - m.picks.len();
                m.hint = Some(if gone == 1 { "1 pick is no longer there".into() } else { format!("{gone} picks are no longer there") });
            }
        }
    }

    /// The merge answered: the Undo bar, then the list (and the opened page, now the kept one).
    pub(in crate::home) fn merged(&mut self, ctx: &egui::Context, store: &Backend, v: &Json, words: String, name: String) {
        let merge = v["merge"].as_i64().or_else(|| v["merge"].as_str().and_then(|s| s.parse().ok()));
        let until = ctx.input(|i| i.time) + NOTE_SECS;
        let words = match v["theirs"].as_u64() {
            None | Some(0) => words,
            Some(n) => apart_words(n, &name),
        };
        self.alb.ppl.merge.note = Some(Note { text: words, merge, until });
        let person = v["person"].as_str().map(str::to_string);
        if let Some(op) = self.alb.open.as_mut()
            && op.name.is_empty()
        {
            op.name = name;
        }
        let open = self.alb.open.is_some();
        self.people_settled(ctx, store, None, if open { person } else { None }, None);
    }

    pub(in crate::home) fn unmerged(&mut self, ctx: &egui::Context, store: &Backend, words: &str) {
        let until = ctx.input(|i| i.time) + NOTE_SECS;
        self.alb.ppl.merge.note = Some(Note { text: words.into(), merge: None, until });
        // An undone "Same person?" Yes may be asked again: let the list show it.
        self.alb.ppl.answered.clear();
        let id = self.alb.open.as_ref().map(|c| c.id.clone());
        self.people_changed(ctx, store, id);
    }

    pub(super) fn merge_call(
        &mut self,
        ctx: &egui::Context,
        store: &Backend,
        url: String,
        body: Json,
        what: Option<&'static str>,
        done: impl FnOnce(Json) -> Got + 'static,
    ) {
        if what.is_some() {
            self.instant_begin();
        }
        let (inbox, ctx2, url2, body2) = (self.library_inbox.clone(), ctx.clone(), url.clone(), body.clone());
        store.call(
            ctx,
            Method::Post,
            &url,
            Some(body.to_string().into_bytes()),
            Box::new(move |a| {
                let g = match a {
                    Ok((200, b)) => done(serde_json::from_slice(&b).unwrap_or_default()),
                    Ok((s, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        PhotoMode::refused(
                            what,
                            v["error"].as_str().map_or(format!("The server said {s}."), str::to_string),
                            (s >= 500).then_some((url2.as_str(), &body2)),
                        )
                    }
                    Err(e) => PhotoMode::refused(what, e, Some((url2.as_str(), &body2))),
                };
                PhotoMode::push(&inbox, &ctx2, g);
            }),
        );
    }

    /// The picker, its confirm and the Undo bar (each only when it shows).
    pub(super) fn merge_ui(&mut self, ctx: &egui::Context, store: &Backend) {
        self.merge_note(ctx, store);
        let Some(from) = self.alb.ppl.merge.from.clone() else { return };
        let alike = self.alb.ppl.merge.alike.clone();
        let picks: Vec<Card> = self.alb.ppl.merge.picked_cards().into_iter().cloned().collect();
        if self.alb.ppl.merge.confirm
            && let [pick] = picks.as_slice()
        {
            self.merge_confirm(ctx, store, &from, pick);
            return;
        }
        let screen = ctx.content_rect();
        let narrow = screen.width() < NARROW;
        let width = PICKER_W.min(screen.width() - 2.0 * house::L);
        let (mut close, mut cancel, mut go, mut clear) = (false, false, false, false);
        let mut query = std::mem::take(&mut self.alb.ppl.merge.query);
        let mut clicked = None;
        let mut enter = false;
        self.alb.ppl.merge.focus = None;
        let footer = self.alb.ppl.merge.footer();
        let ask =
            if self.alb.ppl.merge.ask_names { self.alb.ppl.merge.from.as_ref().map(|f| plan(f, &picks.iter().collect::<Vec<_>>())) } else { None };
        let ask = ask.and_then(|pl| names_line(&pl.going, pl.kept));
        let label = merge_label(picks.len());
        let opens = self.alb.ppl.merge.opens;
        house::dialog(ctx, "people_merge_picker", width, &picker_title(&from), Some(&mut close), |ui| {
            if !narrow {
                let who = if named(&from) { from.name.as_str() } else { "this person" };
                house::note(ui, &format!("Pick any person or group that is really {who}, even if Photos never suggested it."));
                ui.add_space(house::S);
            }
            let s = house::search_box(ui, "people_merge_find", &mut query, "Search names");
            house::target(ctx, "people:merge-search", s.rect);
            ui.add_space(house::S);
            let Some(alike) = alike.as_deref() else {
                house::status_line(ui, house::Status::Loading, "Finding the most alike…");
                return;
            };
            let (people, groups) = filter(alike, &query);
            let face = if narrow { TILE_FACE_NARROW } else { TILE_FACE };
            let max_h = (screen.height() - 300.0).max(160.0);
            let r = egui::ScrollArea::vertical().id_salt(("people_merge_list", opens)).max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                let like = if named(&from) { format!("most like {} first", from.name) } else { "most alike first".into() };
                house::group_heading(ui, "People", &like);
                let mut n = 0;
                clicked = clicked.take().or(self.merge_tiles(ui, ctx, store, &people, face, &mut n, &mut enter));
                if people.is_empty() {
                    house::note(ui, if query.trim().is_empty() { "No named people yet." } else { "No names match." });
                }
                if !groups.is_empty() {
                    ui.add_space(house::M);
                    house::group_heading(ui, "Not named yet", &groups.len().to_string());
                    clicked = clicked.take().or(self.merge_tiles(ui, ctx, store, &groups, face, &mut n, &mut enter));
                }
            });
            house::target(ctx, "people:merge-list", r.inner_rect);
            let look = theme::look();
            if let Some(line) = &ask {
                // Several picks and a name would go: ask in the footer first (James 2026-12-03).
                ui.add_space(house::S);
                let r = ui.add(egui::Label::new(egui::RichText::new(line).size(house::NOTE).color(theme::text())).wrap());
                house::target(ctx, "people:merge-names", r.rect);
                let b = starbase_design::ui::dialog_footer(ui, look, &["Cancel", "Merge"], true);
                house::target(ctx, "people:merge-names-cancel", b[0].rect);
                house::target(ctx, "people:merge-names-go", b[1].rect);
                if b[0].clicked() {
                    self.alb.ppl.merge.ask_names = false;
                }
                // Enter here is Merge too (unless Cancel has the focus: then it clicks Cancel).
                go = b[1].clicked() || (enter_key(ctx) && !b[0].has_focus());
                return;
            }
            let link = (picks.len() >= 2).then_some("Clear");
            let f = [footer[0].as_str(), footer[1].as_str(), footer[2].as_str()];
            let (note, l, b) = starbase_design::ui::dialog_footer_rich(ui, look, f, link, &["Cancel", &label], !picks.is_empty());
            house::target(ctx, "people:merge-picked", note);
            if let Some(l) = l {
                house::target(ctx, "people:merge-clear", l.rect);
                clear = l.clicked();
            }
            house::target(ctx, "people:merge-cancel", b[0].rect);
            house::target(ctx, "people:merge-go", b[1].rect);
            cancel = b[0].clicked();
            // Enter = Merge (a tile's Enter, or Enter with nothing focused); a focused Cancel /
            // Clear answers Enter itself.
            let free = ctx.memory(|m| m.focused().is_none());
            enter |= enter_key(ctx) && free;
            go = (b[1].clicked() || enter) && !picks.is_empty();
        });
        let asking = ask.is_some();
        let m = &mut self.alb.ppl.merge;
        m.query = query;
        if let Some(id) = clicked {
            m.toggle(&id);
        }
        if clear {
            m.picks.clear();
            m.hint = None;
        }
        let esc = starbase_design::typing::escape_pressed(ctx);
        if asking && esc {
            m.ask_names = false;
        } else if close || cancel || esc {
            m.close();
        } else if go && !picks.is_empty() {
            // Only not-named faces (or a group joining a named person): merge at once, Undo
            // after. A confirm only when a named person would lose their name (James 2026-12-03).
            let refs: Vec<&Card> = picks.iter().collect();
            let pl = plan(&from, &refs);
            if !asking && !pl.going.is_empty() {
                if picks.len() >= 2 {
                    m.ask_names = true;
                } else {
                    m.confirm = true;
                }
            } else if picks.len() == 1 {
                let (moved, kept) = direction(&from, &picks[0]);
                let (moved, kept) = (moved.clone(), kept.clone());
                m.close();
                self.join(ctx, store, &moved, &kept);
            } else {
                let (ids, kept) = (pl.ids, pl.kept.clone());
                let guess: u64 = std::iter::once(&from).chain(picks.iter()).filter(|c| c.id != kept.id).map(|c| c.count).sum::<u64>() + kept.count;
                m.close();
                self.join_many(ctx, store, ids, &kept, guess);
            }
        }
    }

    /// One wrapped row of face tiles; returns the clicked one's id. `n` numbers the tiles across
    /// both lists (`people:pick:N`, in the snapshot's `tiles` order).
    #[allow(clippy::too_many_arguments)]
    fn merge_tiles(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        store: &Backend,
        list: &[&Card],
        face: f32,
        n: &mut usize,
        enter: &mut bool,
    ) -> Option<String> {
        let mut out = None;
        let picked = self.alb.ppl.merge.picks.clone();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(house::S, house::S);
            for c in list {
                let h = house::S + face + house::XS + if named(c) { 2.0 * LINE } else { LINE } + house::S;
                let (rect, resp) = ui.allocate_exact_size(vec2(TILE_W, h), Sense::click());
                house::target(ctx, &format!("people:pick:{n}"), rect);
                match starbase_design::ui::tile_input(ui, &resp) {
                    TileInput::Toggle => out = Some(c.id.clone()),
                    TileInput::Enter => *enter = true,
                    TileInput::None => {}
                }
                if resp.has_focus() {
                    self.alb.ppl.merge.focus = Some(*n);
                }
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, picked.contains(&c.id), tile_label(c)));
                *n += 1;
                let on = picked.contains(&c.id);
                let p = ui.painter_at(rect);
                if on {
                    p.rect_filled(rect, house::PANEL_RADIUS, theme::BLUE.gamma_multiply(0.25));
                } else if resp.hovered() {
                    p.rect_filled(rect, house::PANEL_RADIUS, theme::menu_hover());
                }
                let centre = rect.center_top() + vec2(0.0, house::S + face / 2.0);
                match (&c.cover, c.bx) {
                    (Some((id, v)), Some(bx)) => self.face_ui(ctx, store, &p, (id, v, bx), c.face, centre, face / 2.0),
                    _ => {
                        p.circle_filled(centre, face / 2.0, theme::menu_hover());
                    }
                }
                if on {
                    p.circle_stroke(centre, face / 2.0 + 1.5, egui::Stroke::new(3.0, theme::BLUE));
                    // The tick badge (not colour alone), at the face's top right.
                    let at = centre + vec2(face * 0.36, -face * 0.36);
                    p.circle_filled(at, 11.5, theme::look().card);
                    starbase_design::ui::tick_mark(&p, theme::look(), at, 10.0, true);
                }
                let mut y = rect.min.y + house::S + face + house::XS;
                if named(c) {
                    one_line(&p, egui::pos2(rect.center().x, y), &c.name, TILE_W - house::S, house::NOTE, theme::text());
                    y += LINE;
                }
                one_line(&p, egui::pos2(rect.center().x, y), &pictures(c.count), TILE_W - house::S, house::NOTE, theme::text_dim());
                if resp.has_focus() {
                    starbase_design::ui::focus_ring(&p, theme::look(), rect.shrink(1.0), house::PANEL_RADIUS.into());
                }
            }
        });
        out
    }

    /// "Merge into Sam?": both faces, the words, Cancel / Merge.
    fn merge_confirm(&mut self, ctx: &egui::Context, store: &Backend, from: &Card, pick: &Card) {
        let (moved, kept) = direction(from, pick);
        let (title, body) = confirm_words(moved, kept);
        let answer = self.join_dialog(ctx, store, "people_merge_confirm", (moved, kept), (&title, &body), "Cancel", "people:merge-confirm");
        // Enter = Merge (a focused Cancel answers Enter itself, as Alt).
        let answer = if answer == Answer::None && enter_key(ctx) { Answer::Go } else { answer };
        match answer {
            Answer::Go => {
                self.alb.ppl.merge.close();
                self.join(ctx, store, moved, kept);
            }
            // Back to the picker, the pick kept (Cancel or Escape).
            Answer::Alt => self.alb.ppl.merge.confirm = false,
            Answer::Close if starbase_design::typing::escape_pressed(ctx) => self.alb.ppl.merge.confirm = false,
            Answer::Close => self.alb.ppl.merge.close(),
            Answer::None => {}
        }
    }

    /// A join question (picker confirm, naming's "already exists"): both faces with an arrow,
    /// the words, then `alt` / Merge. Targets `<targets>-cancel` (the `alt` button) and `-go`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn join_dialog(
        &mut self,
        ctx: &egui::Context,
        store: &Backend,
        id: &str,
        (moved, kept): (&Card, &Card),
        (title, body): (&str, &str),
        alt: &str,
        targets: &str,
    ) -> Answer {
        let width = CONFIRM_W.min(ctx.content_rect().width() - 2.0 * house::L);
        let (mut close, mut cancel, mut go) = (false, false, false);
        house::dialog(ctx, id, width, title, Some(&mut close), |ui| {
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), TILE_FACE + house::M), Sense::hover());
            let p = ui.painter_at(row);
            let mid = row.center();
            for (c, dx) in [(moved, -TILE_FACE), (kept, TILE_FACE)] {
                let centre = mid + vec2(dx, 0.0);
                match (&c.cover, c.bx) {
                    (Some((id, v)), Some(bx)) => self.face_ui(ctx, store, &p, (id, v, bx), c.face, centre, TILE_FACE / 2.0),
                    _ => {
                        p.circle_filled(centre, TILE_FACE / 2.0, theme::menu_hover());
                    }
                }
            }
            one_line(&p, mid - vec2(0.0, house::NOTE), "→", TILE_FACE, house::TITLE, theme::text_dim());
            house::note(ui, body);
            let b = starbase_design::ui::dialog_footer(ui, theme::look(), &[alt, "Merge"], true);
            house::target(ctx, &format!("{targets}-cancel"), b[0].rect);
            house::target(ctx, &format!("{targets}-go"), b[1].rect);
            cancel = b[0].clicked();
            go = b[1].clicked();
        });
        if go {
            Answer::Go
        } else if cancel {
            Answer::Alt
        } else if close || starbase_design::typing::escape_pressed(ctx) {
            Answer::Close
        } else {
            Answer::None
        }
    }

    /// Join `moved` into `kept` (the merge call; its answer shows the Undo bar).
    pub(in crate::home::photos) fn join(&mut self, ctx: &egui::Context, store: &Backend, moved: &Card, kept: &Card) {
        let words = merged_words(moved, kept);
        let name = kept.name.clone();
        let body = json!({"ids": [moved.id], "into": kept.id});
        self.merge_call(ctx, store, "api/photos/people/merge".into(), body, Some("merge"), move |v| Got::Merged(v, words, name));
        self.merge_now(std::slice::from_ref(&moved.id), kept);
    }

    /// Shown at once: the joined groups leave the lists, the kept one takes their pictures (and
    /// the open page becomes the kept person's).
    pub(super) fn merge_now(&mut self, ids: &[String], kept: &Card) {
        let ppl = &mut self.alb.ppl;
        let sum: u64 = ppl.named.iter().chain(ppl.groups.iter()).filter(|c| ids.contains(&c.id) && c.id != kept.id).map(|c| c.count).sum();
        super::instant::merge_cards(&mut ppl.named, &mut ppl.groups, ids, &kept.id);
        if let Some(o) = self.alb.open.as_mut().filter(|o| ids.contains(&o.id)) {
            let moved = o.id != kept.id;
            o.id = kept.id.clone();
            if !kept.name.is_empty() {
                o.name = kept.name.clone();
            }
            o.count = kept.count + sum.max(o.count);
            if moved {
                self.drop_choices();
            }
        }
    }

    /// Join every one of `ids` into `kept` in one call (all or nothing on the server, one Undo).
    /// `guess` (the tiles' sum) words the bar only if the answer lacks the exact count.
    fn join_many(&mut self, ctx: &egui::Context, store: &Backend, ids: Vec<String>, kept: &Card, guess: u64) {
        let (name, joined) = (kept.name.clone(), ids.len());
        let moved = ids.clone();
        let body = json!({"ids": ids, "into": kept.id});
        self.merge_call(ctx, store, "api/photos/people/merge".into(), body, Some("merge"), move |v| {
            let words = many_merged_words(v["pictures"].as_u64().unwrap_or(guess), joined, &name);
            Got::Merged(v, words, name)
        });
        self.merge_now(&moved, kept);
    }

    /// The shared message bar: "Merged 14 pictures into Sam · Undo", then "Merge undone".
    fn merge_note(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(note) = self.alb.ppl.merge.note.as_ref() else { return };
        let undo = note.merge;
        // An answer in "Look at all" can be a No alone: that is no merge to undo.
        let undone = if note.text.starts_with("Merged") { "Merge undone" } else { "Undone" };
        let mut msg = Some(starbase_design::ui::Message {
            second: None,
            text: note.text.clone(),
            action: undo.map(|_| "Undo".to_string()),
            owner: "photos-people".into(),
            until: note.until,
        });
        let out = starbase_design::ui::message_bar(ctx, theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.action_clicked
            && let Some(m) = undo
        {
            self.alb.ppl.merge.note = None;
            self.merge_call(ctx, store, format!("api/photos/people/merges/{m}/undo"), json!({}), None, move |v| {
                Got::Unmerged(done_and_left(undone, &v))
            });
        } else if out.closed || msg.is_none() {
            self.alb.ppl.merge.note = None;
        } else if let (Some(n), Some(m)) = (self.alb.ppl.merge.note.as_mut(), msg) {
            n.until = m.until;
        }
    }
}

/// A picker section heading: "People" and a muted note ("most like Sam first", a count).
#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    fn card(id: &str, name: &str, count: u64) -> Card {
        Card { id: id.into(), name: name.into(), count, ..Default::default() }
    }

    #[test]
    fn picker_filters_by_name_and_hides_groups_while_typing() {
        let all = [card("p1", "Ada", 188), card("g1", "", 14), card("p2", "Mae", 61), card("p3", "Grandad Ted", 40), card("g2", "", 9)];
        let (p, g) = filter(&all, "");
        assert_eq!(p.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["p1", "p2", "p3"]);
        assert_eq!(g.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["g1", "g2"]);
        let (p, g) = filter(&all, "mAe");
        assert_eq!(p.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Mae"]);
        assert!(g.is_empty());
        let (p, _) = filter(&all, "zz");
        assert!(p.is_empty());
    }

    #[test]
    fn merge_waits_for_a_pick() {
        let mut m = Merge { from: Some(card("p1", "Sam", 214)), alike: Some(vec![card("g1", "", 14)]), ..Default::default() };
        assert_eq!(m.test_state()["can_merge"], false);
        assert_eq!(picked_line(&[]).concat(), "Pick who it is (pick as many as you like)");
        m.toggle("g1");
        assert_eq!(m.test_state()["can_merge"], true);
        assert_eq!(m.test_state()["picked"], "g1");
        assert_eq!(picked_line(&[&card("g1", "", 14)]).concat(), "Picked: Not named yet · 14 pictures");
        assert_eq!(picked_line(&[&card("p2", "Mae", 1)]).concat(), "Picked: Mae · 1 picture");
    }

    fn janice_row() -> Vec<Card> {
        let mut v = vec![card("p1", "Janice Hyde", 44), card("p2", "Pauline", 4), card("p3", "Ellie Durant", 262)];
        v.extend((1..=5).map(|i| card(&format!("g{i}"), "", 1)));
        v
    }

    #[test]
    fn several_picks_line_label_and_toggle() {
        let all = janice_row();
        let mut m = Merge { from: Some(card("g0", "", 1)), alike: Some(all), ..Default::default() };
        for id in ["p1", "g1", "g2", "g3", "g4"] {
            m.toggle(id);
        }
        assert_eq!(m.footer(), ["Picked: ".to_string(), "Janice Hyde + 4 unnamed".into(), " · 48 pictures".into()]);
        assert_eq!(merge_label(m.picks.len()), "Merge 5");
        assert_eq!(merge_label(1), "Merge");
        m.toggle("g2");
        assert_eq!(m.picks, ["p1", "g1", "g3", "g4"], "untick keeps the order");
        m.toggle("g2");
        assert_eq!(m.picks.last().map(String::as_str), Some("g2"));
        // Picks stay while a search hides the groups.
        m.query = "jan".into();
        assert_eq!(m.test_state()["tiles"].as_array().map(Vec::len), Some(1));
        assert_eq!(m.test_state()["picks"].as_array().map(Vec::len), Some(5));
        assert_eq!(m.footer()[1], "Janice Hyde + 4 unnamed");
        m.query.clear();
        assert_eq!(m.test_state()["tiles"][3]["picked"], true);
        let five: Vec<Card> = (1..=5).map(|i| card(&format!("g{i}"), "", 1)).collect();
        assert_eq!(picked_line(&five.iter().collect::<Vec<_>>())[1], "5 unnamed");
        let named = [card("a", "A", 1), card("b", "B", 1), card("c", "C", 1), card("d", "D", 1)];
        assert_eq!(picked_line(&named.iter().collect::<Vec<_>>())[1], "A, B + 2 more named");
    }

    #[test]
    fn at_most_fifty_ticks() {
        let all: Vec<Card> = (0..60).map(|i| card(&format!("g{i}"), "", 1)).collect();
        let mut m = Merge { from: Some(card("x", "", 1)), alike: Some(all), ..Default::default() };
        for i in 0..51 {
            m.toggle(&format!("g{i}"));
        }
        assert_eq!(m.picks.len(), MAX_PICKS);
        assert_eq!(m.hint.as_deref(), Some("Up to 50 at a time"));
        assert!(m.footer()[2].ends_with("· Up to 50 at a time"));
        m.toggle("g0");
        assert_eq!((m.picks.len(), m.hint.is_none()), (49, true), "unticking still works and clears the hint");
    }

    #[test]
    fn plan_keeps_the_page_or_the_first_named_and_says_which_names_go() {
        let all = janice_row();
        let by = |id: &str| all.iter().find(|c| c.id == id).unwrap();
        let g0 = card("g0", "", 1);
        // James's case: a not-named page, Janice + 4 groups: everything joins Janice, no name goes.
        let pl = plan(&g0, &[by("p1"), by("g1"), by("g2"), by("g3"), by("g4")]);
        assert_eq!((pl.kept.id.as_str(), pl.ids.clone()), ("p1", vec!["g0".to_string(), "g1".into(), "g2".into(), "g3".into(), "g4".into()]));
        assert_eq!(names_line(&pl.going, pl.kept), None);
        // A named page keeps its name; ticked named people lose theirs.
        let jan = by("p1").clone();
        let pl = plan(&jan, &[by("p2"), by("g1"), by("p3")]);
        assert_eq!((pl.kept.id.as_str(), pl.ids.len()), ("p1", 3));
        assert_eq!(names_line(&pl.going, pl.kept).as_deref(), Some("Pauline and Ellie Durant will become Janice Hyde. Their names will go."));
        let pl = plan(&jan, &[by("p2")]);
        assert_eq!(names_line(&pl.going, pl.kept).as_deref(), Some("Pauline will become Janice Hyde. Their name will go."));
        assert_eq!(many_merged_words(48, 5, "Janice Hyde"), "Merged 48 pictures (5 groups) into Janice Hyde");
    }

    #[test]
    fn a_reload_drops_picks_that_are_gone() {
        let mut p = PhotoMode::default();
        p.alb.ppl.merge.from = Some(card("g0", "", 1));
        p.alb.ppl.merge.alike = Some(janice_row());
        p.alb.ppl.merge.picks = vec!["p1".into(), "g9".into()];
        p.take_alike("g0", &json!([{"id": "p1", "name": "Janice Hyde", "count": 44}]));
        let m = &p.alb.ppl.merge;
        assert_eq!((m.picks.clone(), m.hint.as_deref()), (vec!["p1".to_string()], Some("1 pick is no longer there")));
    }

    #[test]
    fn confirm_says_what_happens_and_the_named_one_wins() {
        let (sam, ada, g) = (card("p1", "Sam", 214), card("p2", "Ada", 188), card("g1", "", 14));
        let (moved, kept) = direction(&sam, &g);
        assert_eq!((moved.id.as_str(), kept.id.as_str()), ("g1", "p1"));
        assert_eq!(
            confirm_words(moved, kept),
            ("Merge into Sam?".to_string(), "Join 14 pictures of this not-named group into Sam? You can undo this.".to_string())
        );
        // From a not-named page, picking Sam joins the group into Sam.
        let (moved, kept) = direction(&g, &sam);
        assert_eq!((moved.id.as_str(), kept.id.as_str()), ("g1", "p1"));
        let (moved, kept) = direction(&sam, &ada);
        assert_eq!(confirm_words(moved, kept).1, "Join Ada's 188 pictures into Sam? The name Ada goes. You can undo this.");
        assert_eq!(merged_words(&g, &sam), "Merged 14 pictures into Sam");
        assert_eq!(picker_title(&sam), "Who else is Sam?");
        assert_eq!(picker_title(&g), "Who else is this person?");
    }

    fn press(h: &mut egui_kittest::Harness<'_, PhotoMode>, target: &str) {
        let c = house::targets(&h.ctx).get(target).cloned().unwrap_or_else(|| panic!("missing target {target}"));
        let at = egui::pos2(c[0].as_f64().expect("x") as f32, c[1].as_f64().expect("y") as f32);
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(3);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            h.run_steps(3);
        }
    }

    fn picker(from: Card) -> egui_kittest::Harness<'static, PhotoMode> {
        let store = Backend::default();
        let mut p = PhotoMode::default();
        p.alb.ppl.merge.from = Some(from);
        p.alb.ppl.merge.alike = Some(vec![card("p2", "Mae", 1), card("p3", "Sam", 214), card("g2", "", 14)]);
        let mut h = egui_kittest::Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .build_ui_state(move |ui, p: &mut PhotoMode| p.merge_ui(ui.ctx(), &store), p);
        // Fonts and the house theme before the first frame (as web.rs does).
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        theme::install(&h.ctx);
        h.run_steps(3);
        h
    }

    /// Rendered: typing "Mae" leaves only Mae; Merge does nothing until a pick; the confirm
    /// says what happens for a not-named group joining a named person.
    #[test]
    fn kittest_picker_filters_waits_for_a_pick_and_confirms() {
        let mut h = picker(card("g1", "", 3));
        assert!(house::targets(&h.ctx).get("people:pick:2").is_some(), "three tiles before typing");
        press(&mut h, "people:merge-search");
        h.event(egui::Event::Text("Mae".into()));
        h.run_steps(3);
        let t = house::targets(&h.ctx);
        assert!(t.get("people:pick:0").is_some() && !t.get("people:pick:1").is_some(), "only Mae after typing Mae");
        assert_eq!(h.state().alb.ppl.merge.test_state()["tiles"][0]["name"], "Mae");
        press(&mut h, "people:merge-go");
        assert!(!h.state().alb.ppl.merge.confirm, "Merge must wait for a pick");
        press(&mut h, "people:pick:0");
        assert_eq!(h.state().alb.ppl.merge.picks, ["p2"]);
        press(&mut h, "people:merge-go");
        let m = &h.state().alb.ppl.merge;
        assert!(!m.confirm && m.from.is_none(), "no name goes: Merge goes at once, no confirm");
    }

    /// The merge says it when somebody stayed apart, still with Undo.
    #[test]
    fn a_merge_says_who_stayed_apart_without_a_name() {
        for (theirs, text) in [
            (0, "Merged 3 into Mae"),
            (1, "Merged the others into Mae. 1 was left as it is: someone else has given it another name."),
            (2, "Merged the others into Mae. 2 were left as they are: someone else has given them other names."),
        ] {
            let mut p = PhotoMode::default();
            let v = json!({"person": "p1", "merge": 7, "left": theirs, "theirs": theirs});
            p.merged(&egui::Context::default(), &Backend::default(), &v, "Merged 3 into Mae".into(), "Mae".into());
            let s = p.alb.ppl.merge.test_state();
            assert_eq!((s["note"].as_str(), s["note_undo"].as_bool()), (Some(text), Some(true)));
        }
    }

    /// Back to the People list after a merge: the picker closes but the Undo bar stays.
    #[test]
    fn leaving_the_page_keeps_the_undo_bar() {
        let mut p = PhotoMode::default();
        p.alb.open = Some(card("p1", "Mae", 12));
        p.alb.ppl.merge.from = Some(card("g1", "", 2));
        p.alb.ppl.merge.note = Some(Note { text: "Merged 2 pictures into Mae".into(), merge: Some(7), until: 10.0 });
        p.person_close();
        assert!(p.alb.open.is_none() && p.alb.ppl.merge.from.is_none(), "page and picker closed");
        let s = p.alb.ppl.merge.test_state();
        assert_eq!(s["note"], "Merged 2 pictures into Mae");
        assert_eq!(s["note_undo"], true, "Undo still offered on the list");
    }

    /// After a merge the reopened page counts the joined pictures (was the old "2 pictures").
    #[test]
    fn reopened_page_after_a_merge_shows_the_new_count() {
        let mut p = PhotoMode::default();
        p.alb.tab = albums::Tab::People;
        p.alb.open = Some(card("p1", "Mae", 2));
        let key = p.alb.open.as_ref().map(Card::key).unwrap_or_default();
        let photos: Vec<Json> = (0..6).map(|i| json!({ "id": format!("x{i}") })).collect();
        p.take_opened(albums::Tab::People, &key, &json!({ "id": "p1", "name": "Mae", "faces": [], "photos": photos }));
        assert_eq!(p.alb.open.as_ref().map(|c| c.count), Some(6));
    }

    /// Rendered (card 210): tick Sam and a group from a not-named page, Merge 2 goes at once (no
    /// name goes); tick Mae and Sam from a group page: the footer asks first, Cancel keeps the picks.
    #[test]
    fn kittest_several_picks_merge_and_ask_when_names_go() {
        let mut h = picker(card("g1", "", 3));
        press(&mut h, "people:pick:1");
        press(&mut h, "people:pick:2");
        let s = h.state().alb.ppl.merge.test_state();
        assert_eq!((s["merge_label"].as_str(), s["footer"].as_str()), (Some("Merge 2"), Some("Picked: Sam + 1 unnamed · 228 pictures")));
        assert!(house::targets(&h.ctx).get("people:merge-clear").is_some(), "Clear shows with two picks");
        press(&mut h, "people:pick:1");
        press(&mut h, "people:pick:1");
        assert_eq!(h.state().alb.ppl.merge.picks, ["g2", "p3"]);
        press(&mut h, "people:merge-go");
        assert!(h.state().alb.ppl.merge.from.is_none(), "no name goes: merged at once, picker closed");

        let mut h = picker(card("p9", "Ada", 5));
        press(&mut h, "people:pick:0");
        press(&mut h, "people:pick:1");
        press(&mut h, "people:merge-go");
        let s = h.state().alb.ppl.merge.test_state();
        assert_eq!(s["ask_names"], true);
        assert_eq!(s["names_line"], "Mae and Sam will become Ada. Their names will go.");
        assert!(h.query_by_label_contains("Their names will go.").is_some(), "the question shows");
        press(&mut h, "people:merge-names-cancel");
        assert_eq!((h.state().alb.ppl.merge.ask_names, h.state().alb.ppl.merge.picks.len()), (false, 2));
        press(&mut h, "people:merge-clear");
        assert!(h.state().alb.ppl.merge.picks.is_empty(), "Clear unticks all");
    }

    fn key(h: &mut egui_kittest::Harness<'_, PhotoMode>, k: egui::Key, shift: bool) {
        h.key_press_modifiers(if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE }, k);
        h.run_steps(3);
    }

    /// Tab until the first tile has the keyboard focus (the search box comes first).
    fn tab_to_first_tile(h: &mut egui_kittest::Harness<'_, PhotoMode>) {
        for _ in 0..6 {
            if h.state().alb.ppl.merge.focus == Some(0) {
                return;
            }
            key(h, egui::Key::Tab, false);
        }
        panic!("Tab never reached the first tile: {:?}", h.state().alb.ppl.merge.focus);
    }

    /// Keyboard (card 210, spec 5): Tab / Shift+Tab move between tiles, Space ticks and unticks,
    /// Enter is Merge (never a tick), Escape in the confirm goes back with the pick kept, Enter in
    /// the confirm merges.
    #[test]
    fn kittest_keyboard_tab_space_enter_escape() {
        // From a named person, so ticking Mae (her name would go) needs the confirm.
        let mut h = picker(card("p1", "Ada", 188));
        tab_to_first_tile(&mut h);
        key(&mut h, egui::Key::Tab, false);
        assert_eq!(h.state().alb.ppl.merge.focus, Some(1), "Tab moves to the next tile");
        key(&mut h, egui::Key::Tab, true);
        assert_eq!(h.state().alb.ppl.merge.focus, Some(0), "Shift+Tab moves back");
        key(&mut h, egui::Key::Space, false);
        assert_eq!(h.state().alb.ppl.merge.picks, ["p2"], "Space ticks");
        key(&mut h, egui::Key::Space, false);
        assert!(h.state().alb.ppl.merge.picks.is_empty(), "Space again unticks");
        key(&mut h, egui::Key::Enter, false);
        assert!(!h.state().alb.ppl.merge.confirm && h.state().alb.ppl.merge.picks.is_empty(), "Enter with no pick does nothing");
        key(&mut h, egui::Key::Space, false);
        key(&mut h, egui::Key::Enter, false);
        let m = &h.state().alb.ppl.merge;
        assert!(m.confirm && m.picks == ["p2"], "Enter = Merge: the confirm opens, the tile is not unticked");
        key(&mut h, egui::Key::Escape, false);
        let m = &h.state().alb.ppl.merge;
        assert!(m.from.is_some() && !m.confirm && m.picks == ["p2"], "Escape in the confirm: back to the picker, pick kept");
        key(&mut h, egui::Key::Enter, false);
        assert!(h.state().alb.ppl.merge.confirm, "Enter opens the confirm again");
        key(&mut h, egui::Key::Enter, false);
        assert!(h.state().alb.ppl.merge.from.is_none(), "Enter in the confirm merges and closes");

        let mut h = picker(card("g1", "", 3));
        tab_to_first_tile(&mut h);
        key(&mut h, egui::Key::Space, false);
        key(&mut h, egui::Key::Escape, false);
        let m = &h.state().alb.ppl.merge;
        assert!(m.from.is_none() && m.picks.is_empty() && m.focus.is_none(), "Escape in the picker closes it, picks cleared");
    }

    /// A mouse click ticks without leaving a focus ring behind.
    #[test]
    fn kittest_click_leaves_no_focus_ring() {
        let mut h = picker(card("g1", "", 3));
        press(&mut h, "people:pick:1");
        let m = &h.state().alb.ppl.merge;
        assert_eq!((m.picks.clone(), m.focus), (vec!["p3".to_string()], None));
    }

    /// Rendered: a named person picked from a named page: the pick's name goes.
    #[test]
    fn kittest_confirm_for_two_named_people() {
        let mut h = picker(card("p1", "Ada", 188));
        press(&mut h, "people:pick:0");
        press(&mut h, "people:merge-go");
        assert!(h.query_by_label_contains("Merge into Ada?").is_some(), "confirm title");
        assert!(h.query_by_label_contains("The name Mae goes.").is_some(), "confirm body");
    }
}
