//! Card 171 slice 2: the notes page as an editor. The note stays a [`Note`] (blocks of styled runs);
//! every edit goes through [`Note::edit`] / [`Note::insert`] / [`Note::remove`], so blocks nobody
//! touched are saved back byte for byte. Positions are (block, character) pairs: characters, never
//! bytes, so é and emoji are one step each.
//!
//! The pure edit operations come first (unit tested on their own), the widget after them.

use std::cell::RefCell;
use std::collections::HashMap;

use egui::{CornerRadius, EventFilter, Id, Key, Pos2, Rect, Sense, Ui, text::CCursor, vec2};

use super::{BODY, Layout, RichNoteOut, lay, paint, render_model};
use crate::note::{Block, Kind, Note, Run, Style};

#[path = "format.rs"]
pub mod format;
#[path = "link.rs"]
pub mod link;
#[path = "paste.rs"]
pub mod paste;
#[path = "toolbar.rs"]
pub mod toolbar;
use crate::ui::Look;
use format::{Cmd, Mark, Para};

/// A caret place: block number and character inside that block's text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub block: usize,
    pub ch: usize,
}

impl Pos {
    pub fn new(block: usize, ch: usize) -> Self {
        Pos { block, ch }
    }
}

fn byte_at(s: &str, ch: usize) -> usize {
    s.char_indices().nth(ch).map_or(s.len(), |(i, _)| i)
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

/// Characters a caret can stand between in block `b` (a kept block's trailing line ends do not count).
pub fn len(note: &Note, b: usize) -> usize {
    let Some(block) = note.blocks().get(b) else { return 0 };
    match block.kind {
        Kind::Kept => chars(block.text().trim_end_matches(['\n', '\r'])),
        Kind::Rule | Kind::Blank => 0,
        _ => chars(&block.text()),
    }
}

fn full_len(note: &Note, b: usize) -> usize {
    note.blocks().get(b).map_or(0, |block| chars(&block.text()))
}

/// Keeps a position inside the note.
pub fn clamp(note: &Note, p: Pos) -> Pos {
    let n = note.blocks().len();
    if n == 0 {
        return Pos::default();
    }
    let block = p.block.min(n - 1);
    Pos { block, ch: p.ch.min(len(note, block)) }
}

/// The note's text without formatting: one line per block (soft lines kept), for tests and copy.
pub fn plain(note: &Note) -> String {
    note.blocks().iter().map(block_plain).collect::<Vec<_>>().join("\n")
}

fn block_plain(b: &Block) -> String {
    match b.kind {
        Kind::Kept => b.text().trim_end_matches(['\n', '\r']).to_string(),
        Kind::Rule | Kind::Blank => String::new(),
        _ => b.text(),
    }
}

/// The plain text between two positions (blocks joined by a line end).
pub fn text_between(note: &Note, a: Pos, b: Pos) -> String {
    let (a, b) = (a.min(b), a.max(b));
    let mut out = String::new();
    for i in a.block..=b.block {
        let t = block_plain(&note.blocks()[i]);
        let from = if i == a.block { a.ch } else { 0 };
        let to = if i == b.block { b.ch } else { chars(&t) };
        out.extend(t.chars().skip(from).take(to.saturating_sub(from)));
        if i < b.block {
            out.push('\n');
        }
    }
    out
}

fn insert_runs(runs: &mut Vec<Run>, at: usize, s: &str) {
    if runs.is_empty() {
        runs.push(Run::plain(s));
        return;
    }
    let mut start = 0;
    let last = runs.len() - 1;
    let mut i = 0;
    // Typing at a run's end continues that run (the one on the left), as in every editor.
    while i < last && at > start + chars(&runs[i].text) {
        start += chars(&runs[i].text);
        i += 1;
    }
    let n = chars(&runs[i].text);
    // A link never grows at its edges: typing just before or after it is plain text.
    if runs[i].link.is_some() && (at >= start + n || at == 0) {
        let style = runs[i].style;
        let j = if at >= start + n { i + 1 } else { i };
        match runs.get_mut(j).filter(|_| j > i) {
            Some(nx) if nx.link.is_none() && nx.style == style => nx.text.insert_str(0, s),
            _ => runs.insert(j, Run { text: s.to_string(), style, link: None }),
        }
        return;
    }
    let r = &mut runs[i];
    let b = byte_at(&r.text, at.saturating_sub(start));
    r.text.insert_str(b, s);
}

fn delete_runs(runs: &mut Vec<Run>, a: usize, b: usize) {
    let mut start = 0;
    for r in runs.iter_mut() {
        let n = chars(&r.text);
        let (from, to) = (a.max(start), b.min(start + n));
        if from < to {
            let (x, y) = (byte_at(&r.text, from - start), byte_at(&r.text, to - start));
            r.text.replace_range(x..y, "");
        }
        start += n;
    }
    if runs.len() > 1 {
        runs.retain(|r| !r.text.is_empty());
    }
}

/// Cuts the runs at `at`: the part after it is returned, the part before stays.
fn split_runs(runs: &mut Vec<Run>, at: usize) -> Vec<Run> {
    let mut tail = Vec::new();
    let mut start = 0;
    let mut keep = Vec::new();
    for mut r in std::mem::take(runs) {
        let n = chars(&r.text);
        if start + n <= at {
            keep.push(r);
        } else if start >= at {
            tail.push(r);
        } else {
            let b = byte_at(&r.text, at - start);
            let after = Run { text: r.text[b..].to_string(), ..r.clone() };
            r.text.truncate(b);
            keep.push(r);
            tail.push(after);
        }
        start += n;
    }
    *runs = keep;
    tail.retain(|r| !r.text.is_empty());
    tail
}

fn append_runs(runs: &mut Vec<Run>, tail: Vec<Run>) {
    runs.retain(|r| !r.text.is_empty());
    for r in tail {
        match runs.last_mut() {
            Some(last) if last.style == r.style && last.link == r.link => last.text.push_str(&r.text),
            _ => runs.push(r),
        }
    }
}

/// Kept blocks write their text as it is: no stray line end may follow an edit.
fn tidy(b: &mut Block) {
    if b.kind == Kind::Kept
        && let Some(last) = b.runs.last_mut()
    {
        let t = last.text.trim_end_matches(['\n', '\r']).len();
        last.text.truncate(t);
    }
}

fn ensure_block(note: &mut Note) {
    if note.blocks().is_empty() {
        note.insert(0, Block::new(Kind::Paragraph, Vec::new()));
    }
}

/// Types `s` (may hold line ends: each one is an Enter) at `at`; returns the caret after it.
pub fn insert(note: &mut Note, at: Pos, s: &str) -> Pos {
    ensure_block(note);
    let mut p = clamp(note, at);
    for (i, piece) in s.split('\n').enumerate() {
        if i > 0 {
            p = enter(note, p);
        }
        let piece = piece.trim_end_matches('\r');
        if piece.is_empty() {
            continue;
        }
        p = insert_piece(note, p, piece);
    }
    p
}

fn insert_piece(note: &mut Note, p: Pos, s: &str) -> Pos {
    let kind = note.blocks()[p.block].kind.clone();
    match kind {
        Kind::Rule => {
            note.insert(p.block + 1, Block::new(Kind::Paragraph, vec![Run::plain(s)]));
            Pos::new(p.block + 1, chars(s))
        }
        Kind::Blank => {
            let b = note.edit(p.block);
            b.kind = Kind::Paragraph;
            b.runs = vec![Run::plain(s)];
            Pos::new(p.block, chars(s))
        }
        Kind::Heading(_) => {
            // A heading is one line: a line end typed into it never gets here (Enter splits).
            let b = note.edit(p.block);
            insert_runs(&mut b.runs, p.ch, s);
            Pos::new(p.block, p.ch + chars(s))
        }
        _ => {
            let b = note.edit(p.block);
            insert_runs(&mut b.runs, p.ch, s);
            tidy(b);
            Pos::new(p.block, p.ch + chars(s))
        }
    }
}

/// Enter at `at`: a new line inside a paragraph, quote or code; a new item in a list; a new
/// paragraph after a heading. Returns the caret after it.
pub fn enter(note: &mut Note, at: Pos) -> Pos {
    ensure_block(note);
    let p = clamp(note, at);
    let kind = note.blocks()[p.block].kind.clone();
    let next = match kind {
        Kind::Paragraph | Kind::Quote | Kind::Code { .. } | Kind::Kept => {
            let b = note.edit(p.block);
            insert_runs(&mut b.runs, p.ch, "\n");
            return Pos::new(p.block, p.ch + 1);
        }
        Kind::Blank => {
            note.insert(p.block + 1, Block::new(Kind::Blank, Vec::new()));
            return Pos::new(p.block + 1, 0);
        }
        Kind::Rule => {
            note.insert(p.block + 1, Block::new(Kind::Paragraph, Vec::new()));
            return Pos::new(p.block + 1, 0);
        }
        Kind::Heading(_) => Kind::Paragraph,
        Kind::Bullet { indent, marker } => Kind::Bullet { indent, marker },
        Kind::Numbered { indent, number } => Kind::Numbered { indent, number: number + 1 },
        Kind::Tick { indent, marker, .. } => Kind::Tick { indent, marker, done: false },
    };
    let tail = split_runs(&mut note.edit(p.block).runs, p.ch);
    note.insert(p.block + 1, Block::new(next, tail));
    Pos::new(p.block + 1, 0)
}

/// Deletes everything between `a` and `b` (either order); returns the caret (the earlier one).
pub fn delete_range(note: &mut Note, a: Pos, b: Pos) -> Pos {
    if note.blocks().is_empty() {
        return Pos::default();
    }
    let (a, b) = (clamp(note, a.min(b)), clamp(note, a.max(b)));
    if a == b {
        return a;
    }
    if a.block == b.block {
        let blk = note.edit(a.block);
        delete_runs(&mut blk.runs, a.ch, b.ch);
        return a;
    }
    // Whole blocks (start of one to start of another): remove them, the rest keeps its bytes.
    if a.ch == 0 && b.ch == 0 {
        for i in (a.block..b.block).rev() {
            note.remove(i);
        }
        return a;
    }
    let b_full = full_len(note, b.block);
    let a_full = full_len(note, a.block);
    // Nothing left of the later block and nothing cut from the earlier one: drop the blocks after it.
    if a.ch >= a_full && b.ch >= b_full {
        for i in (a.block + 1..=b.block).rev() {
            note.remove(i);
        }
        return a;
    }
    let b_kind = note.blocks()[b.block].kind.clone();
    let tail = split_runs(&mut note.edit(b.block).runs, b.ch);
    for i in (a.block + 1..=b.block).rev() {
        note.remove(i);
    }
    let blk = note.edit(a.block);
    delete_runs(&mut blk.runs, a.ch, a_full);
    if matches!(blk.kind, Kind::Rule | Kind::Blank) {
        blk.kind = if matches!(b_kind, Kind::Rule | Kind::Blank) { Kind::Paragraph } else { b_kind };
        blk.runs.clear();
    }
    if matches!(blk.kind, Kind::Heading(_)) {
        let tail = tail.into_iter().map(|r| Run { text: r.text.replace('\n', " "), ..r }).collect();
        append_runs(&mut blk.runs, tail);
    } else {
        append_runs(&mut blk.runs, tail);
    }
    tidy(blk);
    a
}

/// Backspace with no selection: the character before the caret, or joins the block with the one above.
pub fn backspace(note: &mut Note, at: Pos) -> Pos {
    let p = clamp(note, at);
    if p.ch > 0 {
        return delete_range(note, Pos::new(p.block, p.ch - 1), p);
    }
    if p.block == 0 {
        return p;
    }
    let prev = p.block - 1;
    if matches!(note.blocks()[prev].kind, Kind::Rule | Kind::Blank) {
        return delete_range(note, Pos::new(prev, 0), Pos::new(p.block, 0));
    }
    delete_range(note, Pos::new(prev, len(note, prev)), p)
}

/// Delete with no selection: the character after the caret, or joins the next block onto this one.
pub fn delete_forward(note: &mut Note, at: Pos) -> Pos {
    let p = clamp(note, at);
    if p.ch < len(note, p.block) {
        return delete_range(note, p, Pos::new(p.block, p.ch + 1));
    }
    if p.block + 1 >= note.blocks().len() {
        return p;
    }
    if matches!(note.blocks()[p.block + 1].kind, Kind::Rule | Kind::Blank) {
        note.remove(p.block + 1);
        return p;
    }
    if p.ch == 0 && matches!(note.blocks()[p.block].kind, Kind::Rule | Kind::Blank) {
        return delete_range(note, p, Pos::new(p.block + 1, 0));
    }
    delete_range(note, p, Pos::new(p.block + 1, 0))
}

/// One step left / right (across block ends).
pub fn step(note: &Note, p: Pos, right: bool) -> Pos {
    let p = clamp(note, p);
    if right {
        if p.ch < len(note, p.block) {
            Pos::new(p.block, p.ch + 1)
        } else if p.block + 1 < note.blocks().len() {
            Pos::new(p.block + 1, 0)
        } else {
            p
        }
    } else if p.ch > 0 {
        Pos::new(p.block, p.ch - 1)
    } else if p.block > 0 {
        Pos::new(p.block - 1, len(note, p.block - 1))
    } else {
        p
    }
}

/// The end of the note.
pub fn end(note: &Note) -> Pos {
    let n = note.blocks().len();
    if n == 0 { Pos::default() } else { Pos::new(n - 1, len(note, n - 1)) }
}

#[derive(Clone)]
struct Hist {
    note: Note,
    caret: Pos,
    anchor: Pos,
}

/// Undo / redo for one open card: whole-note snapshots (card notes are small), typing grouped.
#[derive(Default)]
pub struct History {
    undo: Vec<Hist>,
    redo: Vec<Hist>,
    /// The last change was plain typing: the next typed character joins the same undo step.
    typing: bool,
}

const UNDO_MAX: usize = 200;

#[cfg(test)]
thread_local! {
    /// Test only: how many times a History was copied (the editor must not copy it per frame).
    static HISTORY_CLONES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Clone for History {
    fn clone(&self) -> Self {
        #[cfg(test)]
        HISTORY_CLONES.with(|c| c.set(c.get() + 1));
        History { undo: self.undo.clone(), redo: self.redo.clone(), typing: self.typing }
    }
}

impl History {
    /// Call before a change. `typing` groups consecutive typed text into one step.
    pub fn record(&mut self, note: &Note, caret: Pos, anchor: Pos, typing: bool) {
        if !(typing && self.typing) {
            self.undo.push(Hist { note: note.clone(), caret, anchor });
            if self.undo.len() > UNDO_MAX {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.typing = typing;
    }
    /// A caret move or click ends the current typing step.
    pub fn break_group(&mut self) {
        self.typing = false;
    }
    pub fn undo(&mut self, note: &mut Note, caret: &mut Pos, anchor: &mut Pos) -> bool {
        let Some(h) = self.undo.pop() else { return false };
        self.redo.push(Hist { note: std::mem::replace(note, h.note), caret: *caret, anchor: *anchor });
        (*caret, *anchor) = (h.caret, h.anchor);
        self.typing = false;
        true
    }
    pub fn redo(&mut self, note: &mut Note, caret: &mut Pos, anchor: &mut Pos) -> bool {
        let Some(h) = self.redo.pop() else { return false };
        self.undo.push(Hist { note: std::mem::replace(note, h.note), caret: *caret, anchor: *anchor });
        (*caret, *anchor) = (h.caret, h.anchor);
        self.typing = false;
        true
    }
    /// Forgets the step just recorded (the command changed nothing).
    pub fn drop_last(&mut self) {
        self.undo.pop();
    }
    pub fn counts(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }
}

/// What the editor did this frame (also kept for the test hook, see [`info`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EditInfo {
    pub rect: Option<Rect>,
    pub caret_rect: Option<Rect>,
    pub focused: bool,
    pub changed: bool,
    pub caret: Pos,
    pub anchor: Pos,
    pub blocks: usize,
    pub undo: usize,
    pub redo: usize,
    /// The note as plain text (no marks): what the person sees.
    pub plain: String,
    /// The look the toolbar shows lit (selection or caret, plus a look kept for the next typed text).
    pub marks: Style,
    /// The style of the caret's block.
    pub para: Para,
    /// Visible ticks: block, done, on-screen box.
    pub ticks: Vec<(usize, bool, Rect)>,
    /// The caret is inside a link (the toolbar Link button is lit), with its address.
    pub link: Option<String>,
    /// The Link form is open.
    pub form: bool,
    /// Link chip, form and spell menu parts this frame: (name, on-screen rect).
    pub parts: Vec<(String, Rect)>,
    /// Misspelt words drawn: (word, on-screen rect).
    pub spelling: Vec<(String, Rect)>,
}

/// The editor had the keyboard last frame (the browser key guard asks, see
/// [`crate::browser::install_format_keys`]).
static KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// A Ctrl+Shift+7/8/9 the browser key guard caught (0 = none).
static WEB_LIST: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn wants_format_keys() -> bool {
    KEYS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Called by the browser key guard for Ctrl+Shift+7 / 8 / 9.
pub fn web_list_chord(n: u8) {
    WEB_LIST.store(n, std::sync::atomic::Ordering::Relaxed);
}

fn list_chord(n: u8) -> Option<Cmd> {
    match n {
        7 => Some(Cmd::List(Para::Numbered)),
        8 => Some(Cmd::List(Para::Bullet)),
        9 => Some(Cmd::List(Para::Tick)),
        _ => None,
    }
}

/// One web or mail address with no spaces (what a paste over selected words turns into a link).
fn safe_url_token(s: &str) -> bool {
    !s.is_empty() && !s.chars().any(char::is_whitespace) && crate::note::safe_link(s)
}

fn act_id(salt: &str) -> Id {
    state_id(salt).with("acts")
}

/// What a link chip / form / spell menu button asked for: one undo step each.
fn run_act(st: &mut State, a: link::Act) -> bool {
    use link::Act;
    match a {
        Act::Close => {
            st.menu = None;
            false
        }
        Act::Cancel => {
            st.form = None;
            false
        }
        Act::Remove(s) => {
            st.history.record(&st.note, st.caret, st.anchor, false);
            link::remove_link(&mut st.note, &s);
            st.history.break_group();
            st.chip = None;
            true
        }
        Act::Apply => {
            let Some(mut f) = st.form.take() else { return false };
            st.history.record(&st.note, st.caret, st.anchor, false);
            match link::apply_form(&mut st.note, &mut f) {
                Some(end) => {
                    st.caret = end;
                    st.anchor = end;
                    st.history.break_group();
                    st.chip = None;
                    true
                }
                None => {
                    st.history.drop_last();
                    st.form = Some(f);
                    false
                }
            }
        }
        Act::Replace { block, from, to, with } => {
            st.menu = None;
            st.history.record(&st.note, st.caret, st.anchor, false);
            let at = delete_range(&mut st.note, Pos::new(block, from), Pos::new(block, to));
            st.caret = insert(&mut st.note, at, &with);
            st.anchor = st.caret;
            st.history.break_group();
            true
        }
    }
}

fn cmd_id(salt: &str) -> Id {
    state_id(salt).with("cmds")
}

/// Asks the editor `salt` to run a toolbar command on its selection next frame (it takes the keyboard
/// back, so typing carries on where it was).
pub fn request(ctx: &egui::Context, salt: &str, cmd: Cmd) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<Cmd>>(cmd_id(salt)).push(cmd));
    ctx.request_repaint();
}

/// Runs one formatting command on the open note. Returns whether the note changed.
fn run(st: &mut State, cmd: Cmd) -> bool {
    if cmd == Cmd::Link {
        st.form = Some(link::open_form(&st.note, st.caret, st.anchor));
        return false;
    }
    let (a, c) = (st.anchor, st.caret);
    st.history.record(&st.note, c, a, false);
    let before = st.note.clone();
    match cmd {
        Cmd::Mark(m) => {
            if !format::toggle_mark(&mut st.note, a, c, m) {
                // Only a caret: the next typed text gets (or loses) the look.
                let mut p = st.pending.unwrap_or_else(|| format::marks_in(&st.note, a, c));
                let on = !m.get(&p);
                m.set(&mut p, on);
                st.pending = Some(p);
            }
        }
        Cmd::Style(p) => (st.anchor, st.caret) = format::set_para(&mut st.note, a, c, p),
        Cmd::List(p) => (st.anchor, st.caret) = format::toggle_list(&mut st.note, a, c, p),
        Cmd::Clear => {
            (st.anchor, st.caret) = format::clear(&mut st.note, a, c);
            st.pending = None;
        }
        Cmd::Indent(deeper) => _ = format::indent(&mut st.note, a, c, deeper),
        Cmd::Link => {}
    }
    let changed = st.note != before;
    if !changed {
        // Nothing to undo: drop the step just recorded.
        st.history.drop_last();
    }
    st.history.break_group();
    changed
}

thread_local! {
    static INFO: RefCell<HashMap<String, EditInfo>> = RefCell::new(HashMap::new());
}

/// The editor's last frame (test hook).
pub fn info(salt: &str) -> Option<EditInfo> {
    INFO.with(|m| m.borrow().get(salt).cloned())
}

/// (block, from, to) of one underlined word.
type Misspelt = (usize, usize, usize);

#[derive(Clone)]
struct State {
    /// The stored text this state belongs to: a different text from outside starts afresh.
    src: String,
    note: Note,
    caret: Pos,
    anchor: Pos,
    history: History,
    rev: u64,
    layout: Option<(u64, Layout)>,
    want_x: Option<f32>,
    /// Bold / italic / strikethrough chosen with only a caret: given to the next typed text.
    pending: Option<Style>,
    /// The link chip shows for this link (kept while the pointer is on the chip itself).
    chip: Option<link::LinkSpan>,
    form: Option<link::Form>,
    spell: Option<(u64, Vec<Misspelt>)>,
    chip_rect: Option<Rect>,
    menu: Option<link::SpellMenu>,
}

impl State {
    fn new(src: &str) -> Self {
        let mut note = Note::parse(src);
        ensure_block(&mut note);
        let caret = end(&note);
        State {
            src: src.to_string(),
            note,
            caret,
            anchor: caret,
            history: History::default(),
            rev: 0,
            layout: None,
            want_x: None,
            pending: None,
            chip: None,
            form: None,
            spell: None,
            chip_rect: None,
            menu: None,
        }
    }
}

fn in_list(note: &Note, p: Pos) -> bool {
    matches!(note.blocks().get(p.block).map(|b| &b.kind), Some(Kind::Bullet { .. } | Kind::Numbered { .. } | Kind::Tick { .. }))
}

/// The editor state of one open note, shared by handle: cloning the handle copies nothing.
type Slot = std::sync::Arc<std::sync::Mutex<Option<State>>>;

fn d_insert(ctx: &egui::Context, id: Id, s: &Slot) {
    ctx.data_mut(|d| d.insert_temp(id, s.clone()));
}

fn state_id(salt: &str) -> Id {
    Id::unique(("rich_note_edit", salt))
}

/// Forget the editor's caret and undo steps (call when the card closes: another card starts clean).
pub fn forget(ctx: &egui::Context, salt: &str) {
    ctx.data_mut(|d| d.remove::<Slot>(state_id(salt)));
    INFO.with(|m| m.borrow_mut().remove(salt));
}

/// Whether the editor had the keyboard last frame (for the box's focus border).
pub fn has_focus(ctx: &egui::Context, salt: &str) -> bool {
    ctx.memory(|m| m.has_focus(state_id(salt)))
}

/// Lines laid out for editing: run text exactly as stored (an unsafe link shows no address suffix),
/// so galley character n is block character n.
fn edit_lines(note: &Note) -> Vec<super::Line> {
    let mut lines = render_model(note);
    for (line, b) in lines.iter_mut().zip(note.blocks()) {
        if matches!(b.kind, Kind::Paragraph | Kind::Heading(_) | Kind::Bullet { .. } | Kind::Numbered { .. } | Kind::Tick { .. } | Kind::Quote) {
            for (s, r) in line.spans.iter_mut().zip(&b.runs) {
                s.text = r.text.clone();
            }
        }
    }
    lines
}

fn hit(layout: &Layout, note: &Note, rect: Rect, pos: Pos2) -> Pos {
    let n = layout.lines.len();
    for (i, l) in layout.lines.iter().enumerate() {
        let top = rect.top() + l.top;
        if pos.y < top + l.height || i + 1 == n {
            let ch = match &l.galley {
                Some(g) => g.cursor_from_pos(pos - Pos2::new(rect.left() + l.left, top)).index.0,
                None => 0,
            };
            return clamp(note, Pos::new(i, ch));
        }
    }
    Pos::default()
}

fn caret_rect(layout: &Layout, rect: Rect, p: Pos) -> Rect {
    let Some(l) = layout.lines.get(p.block) else { return Rect::from_min_size(rect.min, vec2(1.5, BODY + 2.0)) };
    let origin = Pos2::new(rect.left() + l.left, rect.top() + l.top);
    match &l.galley {
        Some(g) => g.pos_from_cursor(CCursor::new(p.ch)).translate(origin.to_vec2()),
        None => Rect::from_min_size(origin, vec2(0.0, BODY + 2.0)),
    }
}

fn selection_rects(layout: &Layout, note: &Note, rect: Rect, a: Pos, b: Pos) -> Vec<Rect> {
    let (s, e) = (a.min(b), a.max(b));
    let mut out = Vec::new();
    for i in s.block..=e.block.min(layout.lines.len().saturating_sub(1)) {
        let l = &layout.lines[i];
        let top = rect.top() + l.top;
        let Some(g) = &l.galley else {
            out.push(Rect::from_min_size(Pos2::new(rect.left() + l.left, top), vec2(6.0, l.height)));
            continue;
        };
        let from = if i == s.block { s.ch } else { 0 };
        let to = if i == e.block { e.ch } else { len(note, i) };
        let origin = Pos2::new(rect.left() + l.left, top).to_vec2();
        let ra = g.pos_from_cursor(CCursor::new(from)).translate(origin);
        let rb = g.pos_from_cursor(CCursor::new(to)).translate(origin);
        // A whole-line selection shows a small mark for the line end it takes along.
        let line_end = if i < e.block { 6.0 } else { 0.0 };
        let right = rect.left() + l.left + g.rect.max.x;
        if (ra.min.y - rb.min.y).abs() < 1.0 {
            out.push(Rect::from_min_max(ra.min, Pos2::new(rb.min.x + line_end, ra.max.y)));
        } else {
            out.push(Rect::from_min_max(ra.min, Pos2::new(right, ra.max.y)));
            if rb.min.y > ra.max.y {
                out.push(Rect::from_min_max(Pos2::new(rect.left() + l.left, ra.max.y), Pos2::new(right, rb.min.y)));
            }
            out.push(Rect::from_min_max(Pos2::new(rect.left() + l.left, rb.min.y), Pos2::new(rb.min.x + line_end, rb.max.y)));
        }
    }
    out
}

/// The notes page as an editor. `src` is the stored note: it is rewritten (untouched blocks byte for
/// byte) only when the person changes something, so opening and closing never changes it.
/// `min_height` makes the whole box clickable; `hint` shows while the note is empty.
pub fn rich_note_edit(ui: &mut Ui, salt: &str, src: &mut String, look: &Look, hint: &str, min_height: f32) -> EditInfo {
    let id = state_id(salt);
    // The state lives in a shared slot: taking it out and putting it back moves it, where a plain
    // get_temp/insert_temp pair copied the whole state (up to 200 undo snapshots) every frame.
    let slot: Slot = ui.ctx().data_mut(|d| d.get_temp::<Slot>(id)).unwrap_or_else(|| {
        let s = Slot::default();
        d_insert(ui.ctx(), id, &s);
        s
    });
    let mut st = slot.lock().ok().and_then(|mut g| g.take()).filter(|s| s.src == *src).unwrap_or_else(|| State::new(src));
    let width = ui.available_width().max(60.0);
    let bold_ready = crate::header::bold(ui.ctx(), BODY).family != egui::FontFamily::Proportional;
    let key = Id::unique((st.rev, width.to_bits(), look.text, look.accent, bold_ready)).value();
    let mut layout = match st.layout.take() {
        Some((k, l)) if k == key => l,
        _ => lay(ui, look, &edit_lines(&st.note), width),
    };
    let height = layout.height.max(BODY + 4.0).max(min_height);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let resp = ui.interact(rect, id, Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::Text);
    let mut changed = false;
    let mut moved = false;
    let shift = ui.input(|i| i.modifiers.shift);
    let mut cmds: Vec<Cmd> = ui.ctx().data_mut(|d| d.remove_temp(cmd_id(salt))).unwrap_or_default();
    if ui.memory(|m| m.has_focus(id))
        && let Some(c) = list_chord(WEB_LIST.swap(0, std::sync::atomic::Ordering::Relaxed))
    {
        cmds.push(c);
    }
    if !cmds.is_empty() {
        for c in cmds {
            changed |= run(&mut st, c);
        }
        resp.request_focus();
        moved = true;
    }
    let acts: Vec<link::Act> = ui.ctx().data_mut(|d| d.remove_temp(act_id(salt))).unwrap_or_default();
    if !acts.is_empty() {
        for a in acts {
            changed |= run_act(&mut st, a);
        }
        // "My dictionary", opened from the word menu, has the keyboard.
        if !crate::ui::dictionary_is_open(ui.ctx()) {
            resp.request_focus();
        }
        moved = true;
    }
    let relay = |ui: &Ui, st: &mut State, layout: &mut Layout| {
        st.rev += 1;
        *layout = lay(ui, look, &edit_lines(&st.note), width);
    };
    if changed {
        relay(ui, &mut st, &mut layout);
    }
    if resp.is_pointer_button_down_on()
        && let Some(p) = resp.interact_pointer_pos()
    {
        let at = hit(&layout, &st.note, rect, p);
        let pressed = ui.input(|i| i.pointer.primary_pressed());
        let on_tick = layout.lines.get(at.block).is_some_and(|l| p.x < rect.left() + l.left - 2.0)
            && matches!(st.note.blocks().get(at.block).map(|b| &b.kind), Some(Kind::Tick { .. }));
        if pressed && on_tick {
            // Clicking a tick flips it (saved as `- [x]`); the caret goes to that item's start.
            st.history.record(&st.note, st.caret, st.anchor, false);
            format::flip_tick(&mut st.note, at.block);
            st.history.break_group();
            resp.request_focus();
            st.caret = Pos::new(at.block, 0);
            st.anchor = st.caret;
            changed = true;
            relay(ui, &mut st, &mut layout);
        } else if pressed {
            resp.request_focus();
            st.caret = at;
            if !shift {
                st.anchor = at;
            }
        } else if resp.dragged() {
            st.caret = at;
        }
        st.history.break_group();
        st.want_x = None;
        moved = true;
    }
    let focused = ui.memory(|m| m.has_focus(id));
    KEYS.store(focused, std::sync::atomic::Ordering::Relaxed);
    if focused {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                EventFilter { tab: in_list(&st.note, st.caret), horizontal_arrows: true, vertical_arrows: true, escape: false },
            )
        });
        let events = ui.input(|i| i.events.clone());
        for ev in events {
            let before = (st.caret, st.anchor);
            let sel_now = st.caret != st.anchor;
            let was = changed;
            changed = false;
            let mut keep_x = false;
            match ev {
                egui::Event::Text(t) | egui::Event::Ime(egui::ImeEvent::Commit(t)) if !t.is_empty() => {
                    let typing = !t.contains('\n');
                    st.history.record(&st.note, st.caret, st.anchor, typing);
                    let at = delete_range(&mut st.note, st.anchor, st.caret);
                    st.caret = insert(&mut st.note, at, &t);
                    if let Some(look) = st.pending {
                        format::set_marks(&mut st.note, at, st.caret, |s| *s = Style { code: s.code, ..look });
                    }
                    if t == " " {
                        // "- ", "1. ", "[] " at a line's start: one undo step back to the typed characters.
                        let typed = st.note.clone();
                        if let Some(c) = format::autoformat(&mut st.note, st.caret) {
                            st.history.record(&typed, st.caret, st.caret, false);
                            st.history.break_group();
                            st.caret = c;
                        }
                    }
                    st.anchor = st.caret;
                    changed = true;
                }
                egui::Event::Paste(t) if !t.is_empty() => {
                    // Slice 5: web/mail/Docs HTML keeps its look (allowlist); text without HTML goes in exactly as it is.
                    let rich = paste::take_html(&t).map(|h| crate::note::html::blocks_from_html(&h)).filter(|b| !b.is_empty());
                    st.history.record(&st.note, st.caret, st.anchor, false);
                    let url = t.trim();
                    if let Some(blocks) = rich {
                        let at = delete_range(&mut st.note, st.anchor, st.caret);
                        st.caret = paste::paste_blocks(&mut st.note, at, blocks);
                        st.anchor = st.caret;
                    } else if sel_now && st.caret.block == st.anchor.block && safe_url_token(url) {
                        // A web address pasted over selected words makes them a link (one undo step).
                        link::set_link(&mut st.note, st.anchor, st.caret, url);
                    } else {
                        let at = delete_range(&mut st.note, st.anchor, st.caret);
                        st.caret = insert(&mut st.note, at, &t);
                        st.anchor = st.caret;
                    }
                    st.history.break_group();
                    changed = true;
                }
                egui::Event::Copy | egui::Event::Cut if st.caret != st.anchor => {
                    let (text, html) = paste::copy_forms(&paste::slice(&st.note, st.anchor, st.caret), &text_between(&st.note, st.anchor, st.caret));
                    ui.ctx().copy_text(text.clone());
                    paste::set_copy(&text, &html);
                    if matches!(ev, egui::Event::Cut) {
                        st.history.record(&st.note, st.caret, st.anchor, false);
                        st.caret = delete_range(&mut st.note, st.anchor, st.caret);
                        st.anchor = st.caret;
                        st.history.break_group();
                        changed = true;
                    }
                }
                egui::Event::Key { key, physical_key, pressed: true, modifiers, .. } => {
                    let cmd = modifiers.command;
                    let sel = st.caret != st.anchor;
                    let chord = if cfg!(target_arch = "wasm32") { None } else { physical_key.filter(|_| cmd && modifiers.shift) };
                    let fmt = match key {
                        Key::B if cmd && !modifiers.shift => Some(Cmd::Mark(Mark::Bold)),
                        Key::I if cmd && !modifiers.shift => Some(Cmd::Mark(Mark::Italic)),
                        Key::K if cmd && !modifiers.shift => Some(Cmd::Link),
                        Key::Tab if in_list(&st.note, st.caret) => Some(Cmd::Indent(!modifiers.shift)),
                        _ => match chord {
                            Some(Key::Num7) => list_chord(7),
                            Some(Key::Num8) => list_chord(8),
                            Some(Key::Num9) => list_chord(9),
                            _ => None,
                        },
                    };
                    if let Some(c) = fmt {
                        changed |= run(&mut st, c);
                    }
                    match key {
                        _ if fmt.is_some() => {}
                        Key::Z if cmd && !modifiers.shift => {
                            changed |= st.history.undo(&mut st.note, &mut st.caret, &mut st.anchor);
                        }
                        Key::Z | Key::Y if cmd => {
                            changed |= st.history.redo(&mut st.note, &mut st.caret, &mut st.anchor);
                        }
                        Key::A if cmd => {
                            st.anchor = Pos::default();
                            st.caret = end(&st.note);
                        }
                        Key::Enter => {
                            st.history.record(&st.note, st.caret, st.anchor, false);
                            let at = delete_range(&mut st.note, st.anchor, st.caret);
                            st.caret = match format::end_list_item(&mut st.note, at) {
                                Some(p) => p,
                                None => enter(&mut st.note, at),
                            };
                            st.anchor = st.caret;
                            changed = true;
                        }
                        Key::Backspace | Key::Delete => {
                            st.history.record(&st.note, st.caret, st.anchor, false);
                            st.caret = if sel {
                                delete_range(&mut st.note, st.anchor, st.caret)
                            } else if key == Key::Backspace && format::unformat_at_start(&mut st.note, st.caret) {
                                st.caret
                            } else if key == Key::Backspace {
                                backspace(&mut st.note, st.caret)
                            } else {
                                delete_forward(&mut st.note, st.caret)
                            };
                            st.anchor = st.caret;
                            st.history.break_group();
                            changed = true;
                        }
                        Key::ArrowLeft | Key::ArrowRight => {
                            let right = key == Key::ArrowRight;
                            st.caret = if sel && !modifiers.shift {
                                if right { st.caret.max(st.anchor) } else { st.caret.min(st.anchor) }
                            } else {
                                step(&st.note, st.caret, right)
                            };
                            if !modifiers.shift {
                                st.anchor = st.caret;
                            }
                        }
                        Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End => {
                            let cr = caret_rect(&layout, rect, st.caret);
                            let (x, y) = match key {
                                Key::ArrowUp => (st.want_x.unwrap_or(cr.left()), cr.top() - 2.0),
                                Key::ArrowDown => (st.want_x.unwrap_or(cr.left()), cr.bottom() + 2.0),
                                Key::Home => (rect.left() - 1.0e5, cr.center().y),
                                _ => (rect.right() + 1.0e5, cr.center().y),
                            };
                            if matches!(key, Key::ArrowUp | Key::ArrowDown) {
                                st.want_x = Some(x);
                                keep_x = true;
                            }
                            st.caret = if key == Key::ArrowUp && cr.top() - 2.0 < rect.top() {
                                Pos::new(0, 0)
                            } else if key == Key::ArrowDown && cr.bottom() + 2.0 > rect.top() + layout.height {
                                end(&st.note)
                            } else {
                                hit(&layout, &st.note, rect, Pos2::new(x, y))
                            };
                            if !modifiers.shift {
                                st.anchor = st.caret;
                            }
                        }
                        Key::Escape => {
                            st.chip = None;
                            ui.memory_mut(|m| m.surrender_focus(id));
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            if (st.caret, st.anchor) != before {
                moved = true;
                if !changed {
                    st.pending = None;
                }
                if !changed {
                    st.history.break_group();
                }
            }
            if !keep_x {
                st.want_x = None;
            }
            if changed {
                // Lay out again at once so the next key (Up/Down) in the same frame sees the new text.
                st.rev += 1;
                layout = lay(ui, look, &edit_lines(&st.note), width);
            }
            changed |= was;
        }
    }
    if changed {
        st.src = st.note.to_markdown();
        *src = st.src.clone();
    }
    st.caret = clamp(&st.note, st.caret);
    st.anchor = clamp(&st.note, st.anchor);

    let painter = ui.painter_at(ui.clip_rect());
    if st.caret != st.anchor {
        let fill = look.accent.gamma_multiply(if focused { 0.25 } else { 0.15 });
        for r in selection_rects(&layout, &st.note, rect, st.anchor, st.caret) {
            painter.rect_filled(r, CornerRadius::ZERO, fill);
        }
    }
    let mut out = RichNoteOut { rect, blocks: layout.lines.len(), opened: None, links: Vec::new(), ticks: Vec::new(), painted: 0 };
    paint(ui, id, look, &layout, rect, false, false, &mut out);
    let empty = st.note.blocks().len() == 1 && len(&st.note, 0) == 0 && matches!(st.note.blocks()[0].kind, Kind::Paragraph | Kind::Blank);
    if empty && !hint.is_empty() {
        painter.text(rect.left_top(), egui::Align2::LEFT_TOP, hint, egui::FontId::proportional(BODY), look.dim);
    }
    let clip = ui.clip_rect();
    let mut parts: Vec<(String, Rect)> = Vec::new();
    let mut spelling: Vec<(String, Rect)> = Vec::new();
    let hook = link::spell();
    let cr = caret_rect(&layout, rect, st.caret);
    if let Some(h) = hook {
        spell_ui(ui, &resp, &mut st, &layout, rect, clip, &h, &mut spelling);
    } else {
        st.spell = None;
        st.menu = None;
    }
    let caret = Rect::from_min_size(Pos2::new(cr.left(), cr.top()), vec2(1.5, cr.height().max(BODY)));
    if focused {
        painter.rect_filled(caret, CornerRadius::ZERO, look.text);
        let to_global = ui.ctx().layer_transform_to_global(ui.layer_id()).unwrap_or_default();
        ui.output_mut(|o| {
            o.ime = Some(egui::output::IMEOutput {
                owner: id,
                context_generation: 0,
                purpose: egui::IMEPurpose::Normal,
                rect: to_global * rect,
                cursor_rect: to_global * caret,
                should_interrupt_composition: false,
                reset_request: None,
                change_cause: Default::default(),
                surrounding_text: Default::default(),
            });
        });
        if moved || changed {
            ui.scroll_to_rect(caret.expand(4.0), None);
        }
    }
    let span_now = if st.caret == st.anchor { link::link_at(&st.note, st.caret) } else { None };
    link_ui(ui, salt, look, &mut st, focused, span_now.clone(), caret, clip, &mut parts);
    if let (Some(h), Some(m)) = (hook, st.menu.clone()) {
        let mut acts = Vec::new();
        let r = link::spell_menu_ui(ui.ctx(), look, salt, &m, &h, &mut acts, &mut parts);
        if let Some(m) = st.menu.as_mut() {
            m.rect = Some(r);
        }
        if crate::typing::consume_escape_over_text(ui.ctx())
            || (ui.input(|i| i.pointer.any_pressed()) && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| !r.contains(p)))
        {
            st.menu = None;
        }
        if !acts.is_empty() {
            ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<Vec<link::Act>>(act_id(salt)).extend(acts));
            ui.ctx().request_repaint();
        }
    }
    let (undo, redo) = st.history.counts();
    let info = EditInfo {
        rect: Some(rect),
        caret_rect: Some(caret),
        focused,
        changed,
        caret: st.caret,
        anchor: st.anchor,
        blocks: st.note.blocks().len(),
        undo,
        redo,
        plain: plain(&st.note),
        marks: st.pending.unwrap_or_else(|| format::marks_in(&st.note, st.anchor, st.caret)),
        para: format::para_at(&st.note, st.caret),
        link: span_now.map(|s| s.url),
        form: st.form.is_some(),
        parts,
        spelling,
        ticks: out
            .ticks
            .iter()
            .map(|r| {
                let b = hit(&layout, &st.note, rect, Pos2::new(rect.right(), r.center().y)).block;
                let done = matches!(st.note.blocks().get(b).map(|x| &x.kind), Some(Kind::Tick { done: true, .. }));
                (b, done, *r)
            })
            .collect(),
    };
    st.layout = Some((Id::unique((st.rev, width.to_bits(), look.text, look.accent, bold_ready)).value(), layout));
    if let Ok(mut g) = slot.lock() {
        *g = Some(st);
    }
    INFO.with(|m| m.borrow_mut().insert(salt.to_string(), info.clone()));
    info
}

/// Red wavy underlines on misspelt words of the blocks in view, and the right-click menu on a word.
#[allow(clippy::too_many_arguments)]
fn spell_ui(
    ui: &mut Ui,
    resp: &egui::Response,
    st: &mut State,
    layout: &Layout,
    rect: Rect,
    clip: Rect,
    h: &link::SpellHook,
    out: &mut Vec<(String, Rect)>,
) {
    let n = layout.lines.len();
    let seen = |l: &super::Laid| rect.top() + l.top + l.height >= clip.top() && rect.top() + l.top <= clip.bottom();
    let first = layout.lines.iter().position(seen).unwrap_or(0);
    let last = layout.lines.iter().rposition(seen).map_or(0, |i| (i + 1).min(n));
    let key = Id::unique(((h.generation)(), st.rev, first, last)).value();
    if st.spell.as_ref().is_none_or(|(k, _)| *k != key) {
        st.spell = Some((key, link::misspelt(&st.note, h, first..last)));
    }
    let marks = st.spell.as_ref().map(|(_, m)| m.clone()).unwrap_or_default();
    let painter = ui.painter_at(clip);
    for &(b, a, z) in &marks {
        let Some(l) = layout.lines.get(b) else { continue };
        let Some(g) = &l.galley else { continue };
        let origin = Pos2::new(rect.left() + l.left, rect.top() + l.top).to_vec2();
        let (r0, r1) = (g.pos_from_cursor(CCursor::new(a)).translate(origin), g.pos_from_cursor(CCursor::new(z)).translate(origin));
        // A word wrapped over two lines is underlined on its first line only.
        let end_x = if (r0.min.y - r1.min.y).abs() < 1.0 { r1.min.x } else { rect.left() + l.left + g.rect.max.x };
        let r = Rect::from_min_max(r0.min, Pos2::new(end_x, r0.max.y));
        let vis = r.intersect(clip);
        if vis.width() <= 0.0 || vis.height() <= 0.0 {
            continue;
        }
        link::wavy(&painter, r);
        out.push((text_between(&st.note, Pos::new(b, a), Pos::new(b, z)), vis));
    }
    if resp.secondary_clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        let at = hit(layout, &st.note, rect, p);
        let mark = marks.iter().find(|&&(b, a, z)| b == at.block && a <= at.ch && at.ch <= z).copied();
        let any = || {
            let (l, end) = (layout.lines.get(at.block)?, Pos::new(at.block, usize::MAX));
            let (a, z) = starbase_spell::word_at(&text_between(&st.note, Pos::new(at.block, 0), end), at.ch)?;
            let on = p - Pos2::new(rect.left() + l.left, rect.top() + l.top);
            link::over_word(l.galley.as_ref()?, a, z, on).then_some((at.block, a, z))
        };
        if let Some((b, a, z)) = mark.or_else(any) {
            let word = text_between(&st.note, Pos::new(b, a), Pos::new(b, z));
            let list = if mark.is_some() { (h.suggest)(&word) } else { Vec::new() };
            st.menu = Some(link::SpellMenu { block: b, from: a, to: z, word, marked: mark.is_some(), list, pos: p, rect: None });
        }
    }
}

/// The link chip under the caret, or the Link form (frame r2-5). Their buttons queue [`link::Act`]s.
#[allow(clippy::too_many_arguments)]
fn link_ui(
    ui: &mut Ui,
    salt: &str,
    look: &Look,
    st: &mut State,
    focused: bool,
    span: Option<link::LinkSpan>,
    caret: Rect,
    clip: Rect,
    parts: &mut Vec<(String, Rect)>,
) {
    let ctx = ui.ctx().clone();
    if focused {
        st.chip = span;
    } else if st.chip.is_some()
        && ui.input(|i| i.pointer.any_pressed())
        && !ui.input(|i| i.pointer.interact_pos()).zip(st.chip_rect).is_some_and(|(p, r)| r.contains(p))
    {
        st.chip = None;
    }
    let mut acts = Vec::new();
    if let Some(mut f) = st.form.take() {
        let at = link::chip_place(caret, clip, link::FORM_H);
        let r = link::form_ui(&ctx, look, salt, &mut f, at, &mut acts, parts);
        st.chip_rect = Some(r);
        if crate::typing::consume_escape(&ctx) {
            acts.push(link::Act::Cancel);
        }
        st.form = Some(f);
    } else if let Some(s) = st.chip.clone() {
        let at = link::chip_place(caret, clip, link::CHIP_H);
        let mut edit = false;
        let r = link::chip_ui(&ctx, look, salt, &s, at, &mut acts, &mut edit, parts);
        st.chip_rect = Some(r);
        if edit {
            st.form =
                Some(link::Form { text: s.text.clone(), url: s.url.clone(), edit: Some(s), fresh: true, sel: (st.anchor, st.caret), bad: false });
            st.chip = None;
        }
    } else {
        st.chip_rect = None;
    }
    if !acts.is_empty() {
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<link::Act>>(act_id(salt)).extend(acts));
        ctx.request_repaint();
    }
}

#[cfg(test)]
#[path = "edit_tests.rs"]
mod tests;
