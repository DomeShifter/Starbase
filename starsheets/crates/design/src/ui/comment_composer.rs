//! The one comment box (card 113) for Sheets, Docs and Slides: a new comment, a reply or an
//! edit, with the "@" list of the people the file is shared with, as in Google Sheets. Typing
//! "@" at a word start lists them, narrowed as you type; Enter, Tab or a click picks one and
//! writes "@Name ". Ctrl+Enter or the main button sends; Escape or Cancel drops the draft only
//! (the card or panel around it stays, #167).
//!
//! Data in, actions out, like `comment_thread.rs`: the app hands in the text, the people and the
//! words, and gets back [`ComposerEvent::Sent`] with the usernames the text names. Loading the
//! people and recording the mentions on the server stay in each app.

use super::{Look, SuggestRow, suggest_keys, suggest_list, text_button};
use crate::current::{space, text};
use crate::half_written::Draft;
use egui::{Align, Id, Key, Layout, Modifiers, Rect, TextBuffer, Ui, vec2};

/// Most names the list shows.
pub const SHOWN: usize = 6;
/// Longest "@…" being typed that still counts as a name (display names can have spaces).
pub const LONGEST: usize = 30;
const LIST_AVATAR: f32 = 28.0;

/// Someone who can be mentioned: the username the server records, the name the text shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    pub username: String,
    pub name: String,
}

/// The "@…" being typed at the end of `text`: (where the "@" is, what follows it). The "@" must
/// start the text or follow a space or newline.
pub fn typing(text: &str) -> Option<(usize, &str)> {
    let at = text.rfind('@')?;
    if text[..at].chars().next_back().is_some_and(|c| !c.is_whitespace()) {
        return None;
    }
    let query = &text[at + 1..];
    (query.chars().count() <= LONGEST && !query.contains('\n')).then_some((at, query))
}

/// People whose display name or username starts with `query` (or has a word that does).
pub fn matching<'a>(people: &'a [Person], query: &str) -> Vec<&'a Person> {
    let q = query.to_lowercase();
    people
        .iter()
        .filter(|p| {
            let (u, n) = (p.username.to_lowercase(), p.name.to_lowercase());
            u.starts_with(&q) || n.starts_with(&q) || n.split_whitespace().any(|w| w.starts_with(&q))
        })
        .take(SHOWN)
        .collect()
}

/// `text` with the "@…" being typed (from `at`) replaced by "@Name ".
pub fn insert(text: &str, at: usize, name: &str) -> String {
    format!("{}@{name} ", &text[..at])
}

/// Usernames of the people named in `text` as "@Name" (the name, then a space, punctuation or the end).
pub fn named(text: &str, people: &[Person]) -> Vec<String> {
    people
        .iter()
        .filter(|p| {
            let tag = format!("@{}", p.name);
            text.match_indices(&tag).any(|(i, _)| {
                let before = text[..i].chars().next_back();
                let after = text[i + tag.len()..].chars().next();
                before.is_none_or(char::is_whitespace) && after.is_none_or(|c| !c.is_alphanumeric())
            })
        })
        .map(|p| p.username.clone())
        .collect()
}

/// What the box is for and its words.
#[derive(Clone, Debug)]
pub struct ComposerView<'a> {
    /// The grey words in an empty box ("Reply or add others with @").
    pub hint: &'a str,
    /// The main button ("Comment", "Reply", "Save").
    pub send: &'a str,
    /// A draft is open: two lines and the Cancel / send buttons. Off: the one-line resting box.
    pub open: bool,
    /// Take the keyboard focus this frame.
    pub focus: bool,
    pub width: f32,
    /// Who the "@" list offers (not the signed-in person).
    pub people: &'a [Person],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposerEvent {
    /// Ctrl+Enter or the main button: the trimmed text and the usernames it names.
    Sent { text: String, named: Vec<String> },
    /// Escape or Cancel: drop the draft (only the draft).
    Cancelled,
}

#[derive(Debug, Default)]
pub struct ComposerOut {
    pub event: Option<ComposerEvent>,
    /// The text changed this frame (typed, or a name picked).
    pub changed: bool,
    pub has_focus: bool,
    /// What the "@" list shows now: (what is typed after "@", the names), for test hooks.
    pub list: Option<(String, Vec<String>)>,
    /// `comment:box`, `comment:send`, `comment:cancel`, `comment:mention-row`, for test targets.
    pub targets: Vec<(&'static str, Rect)>,
}

/// Kept between frames per box.
#[derive(Clone, Copy, Debug, Default)]
struct Memory {
    /// The highlighted row of the list.
    pick: usize,
    /// The list was showing last frame: its keys are taken before the box sees them.
    open: bool,
    /// Where the list was: pressing on it takes the focus off the box, which must not make the
    /// list vanish before the click lands.
    area: Option<Rect>,
    /// Frames left in which the box takes the focus back after a pick.
    refocus: u8,
    /// The box had the focus at the end of last frame (egui drops the focus on Escape before
    /// any widget runs, so this frame's focus cannot tell whose Escape it is).
    focused: bool,
}

/// Draws the box (and its buttons when `view.open`) for `text`; `id` keeps the list's state.
pub fn comment_composer(ui: &mut Ui, look: &Look, id: Id, text: &mut Draft, view: &ComposerView) -> ComposerOut {
    let mut out = ComposerOut::default();
    let mut mem: Memory = ui.data(|d| d.get_temp(id).unwrap_or_default());
    let box_id = id.with("box");
    let had_focus = mem.focused || ui.memory(|m| m.has_focus(box_id));
    // Keys first, before the box sees them: with the list open, the arrows move the highlight and
    // Enter or Tab pick (Enter would add a line, Tab would leave the box).
    let mut picked = false;
    if had_focus
        && mem.open
        && let Some((at, query)) = typing(text.text())
    {
        let rows = matching(view.people, query);
        if suggest_keys(ui, rows.len(), &mut mem.pick, true)
            && let Some(p) = rows.get(mem.pick)
        {
            let new = insert(text.text(), at, &p.name);
            text.replace_with(&new);
            picked = true;
        }
    }
    // Escape drops the draft, never the card or panel around the box (#167); Ctrl+Enter sends.
    let escape = had_focus && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    if escape {
        ui.memory_mut(|m| m.surrender_focus(box_id));
        out.event = Some(ComposerEvent::Cancelled);
    }
    let mut send = had_focus && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
    let r = ui.add(
        egui::TextEdit::multiline(text)
            .id(box_id)
            .hint_text(view.hint)
            .desired_width(view.width)
            .desired_rows(if view.open { 2 } else { 1 })
            .margin(vec2(space::M, space::S))
            .font(egui::FontId::proportional(text::BODY)),
    );
    out.targets.push(("comment:box", r.rect));
    if !escape && (view.focus || mem.refocus > 0) {
        r.request_focus();
    }
    if mem.refocus > 0 {
        mem.refocus -= 1;
        ui.ctx().request_repaint();
    }
    out.changed = r.changed() || picked;
    // The list, while a name is being typed and the box (or the list being clicked) has the attention.
    let typed = typing(text.text()).map(|(at, q)| (at, q.to_string()));
    let rows: Vec<&Person> = typed.as_ref().map_or_else(Vec::new, |(_, q)| matching(view.people, q));
    let on_list = mem.area.is_some_and(|a| ui.input(|i| i.pointer.any_down() && i.pointer.interact_pos().is_some_and(|p| a.contains(p))));
    mem.area = None;
    mem.open = false;
    if let Some((at, query)) = typed.filter(|_| !picked && !escape && !rows.is_empty() && (r.has_focus() || on_list)) {
        mem.pick = mem.pick.min(rows.len() - 1);
        let same = crate::people::SameNames::of_people(view.people.iter().map(|p| (p.name.as_str(), p.username.as_str())));
        let views: Vec<SuggestRow> = rows
            .iter()
            .map(|p| SuggestRow {
                label: p.name.clone(),
                quiet: same.username_shown(&p.name, &p.username, &query).then(|| format!("({})", p.username)),
                hint: Some(crate::people::user_hint(&p.username)),
                lead: true,
                ..Default::default()
            })
            .collect();
        let shown = suggest_list(ui.ctx(), look, &format!("{id:?}"), r.rect, &views, mem.pick, |ui, i, rect| {
            let p = rows[i];
            let fill = crate::people::fill(&super::account_css(&crate::comment_rule::signature(&p.name, &p.username)), &p.name);
            let c = rect.center();
            ui.painter().circle_filled(c, LIST_AVATAR / 2.0, super::rgb(fill));
            let font = egui::FontId::proportional(LIST_AVATAR * 0.5);
            ui.painter().text(c, egui::Align2::CENTER_CENTER, crate::people::initial(&p.name), font, super::rgb(crate::people::INITIALS));
        });
        out.targets.extend(shown.rows.iter().map(|r| ("comment:mention-row", *r)));
        if let Some(i) = shown.picked {
            let new = insert(text.text(), at, &rows[i].name);
            text.replace_with(&new);
            out.changed = true;
            picked = true;
        } else {
            mem.open = true;
            mem.area = Some(shown.area);
            out.list = Some((query, rows.iter().map(|p| p.name.clone()).collect()));
        }
    } else if !picked {
        mem.pick = 0;
    }
    if picked {
        mem.pick = 0;
        mem.refocus = 6;
        r.request_focus();
        // The text changed under the box: the cursor goes after the inserted "@Name ".
        let mut st = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(text.text().chars().count()))));
        st.store(ui.ctx(), r.id);
    }
    out.has_focus = !escape && (r.has_focus() || mem.refocus > 0);
    mem.focused = out.has_focus;
    let ready = !text.text().trim().is_empty();
    if view.open {
        ui.allocate_ui_with_layout(vec2(view.width, crate::current::size::BUTTON_HEIGHT), Layout::right_to_left(Align::Center), |ui| {
            let b = ui.add_enabled(ready, super::primary_button(look, view.send));
            out.targets.push(("comment:send", b.rect));
            send |= b.clicked();
            let c = ui.add(text_button(look, "Cancel"));
            out.targets.push(("comment:cancel", c.rect));
            if c.clicked() {
                out.event = Some(ComposerEvent::Cancelled);
            }
        });
    }
    if send && ready && !escape {
        out.event = Some(ComposerEvent::Sent { text: text.text().trim().to_string(), named: named(text.text(), view.people) });
    }
    ui.data_mut(|d| d.insert_temp(id, mem));
    out
}
