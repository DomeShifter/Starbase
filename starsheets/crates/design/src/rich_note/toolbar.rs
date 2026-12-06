//! Card 171 slice 3: the notes editor's formatting toolbar (frame r2-4): Bold, Italic, Strikethrough |
//! text style menu (Normal text, Heading 1-3) | bullets, numbers, ticks | Clear formatting. Built from
//! the house parts ([`crate::ui::quiet_button`], [`crate::ui::house_dropdown`],
//! [`crate::ui::overflow_toolbar`]: narrow windows move the last buttons into a More menu). Each
//! button has a tooltip; a click runs the command on the editor's selection ([`super::request`]).

use egui::{Image, Rect, RichText, Ui};

use super::format::{Cmd, Mark, Para};
use crate::ui::{Look, Place, ToolbarItem, house_dropdown, menu_row, overflow_toolbar, quiet_button};

/// The toolbar's pictures (the app owns the icon files).
#[derive(Clone, Default)]
pub struct ToolbarIcons {
    pub bold: Option<Image<'static>>,
    pub italic: Option<Image<'static>>,
    pub strike: Option<Image<'static>>,
    pub bullets: Option<Image<'static>>,
    pub numbers: Option<Image<'static>>,
    pub ticks: Option<Image<'static>>,
    pub link: Option<Image<'static>>,
    pub clear: Option<Image<'static>>,
    pub more: Option<Image<'static>>,
}

/// One button: name (test target `<prefix><name>`), tooltip, command, picture.
struct Btn {
    name: &'static str,
    tip: &'static str,
    keys: &'static str,
    cmd: Cmd,
    icon: Option<Image<'static>>,
    word: &'static str,
}

/// What each button says when the pointer rests on it.
pub const TICK_TIP: &str = "Tick list (Ctrl+Shift+9). Ticks in the notes are for you: they are not counted in the Checklist";

fn buttons(icons: &ToolbarIcons) -> (Vec<Btn>, Vec<Btn>) {
    let b = |name, tip, keys, cmd, icon: &Option<Image<'static>>, word| Btn { name, tip, keys, cmd, icon: icon.clone(), word };
    let marks = vec![
        b("bold", "Bold (Ctrl+B)", "Ctrl+B", Cmd::Mark(Mark::Bold), &icons.bold, "B"),
        b("italic", "Italic (Ctrl+I)", "Ctrl+I", Cmd::Mark(Mark::Italic), &icons.italic, "I"),
        b("strike", "Strikethrough", "", Cmd::Mark(Mark::Strike), &icons.strike, "S"),
    ];
    let rest = vec![
        b("bullets", "Bulleted list (Ctrl+Shift+8)", "Ctrl+Shift+8", Cmd::List(Para::Bullet), &icons.bullets, "•"),
        b("numbers", "Numbered list (Ctrl+Shift+7)", "Ctrl+Shift+7", Cmd::List(Para::Numbered), &icons.numbers, "1."),
        b("ticks", TICK_TIP, "Ctrl+Shift+9", Cmd::List(Para::Tick), &icons.ticks, "☐"),
        b("link", "Link (Ctrl+K)", "Ctrl+K", Cmd::Link, &icons.link, "Link"),
        b("clear", "Clear formatting", "", Cmd::Clear, &icons.clear, "Tx"),
    ];
    (marks, rest)
}

fn lit(cmd: Cmd, info: &super::EditInfo) -> bool {
    match cmd {
        Cmd::Mark(m) => m.get(&info.marks),
        Cmd::List(p) => info.para == p,
        Cmd::Link => info.link.is_some() || info.form,
        _ => false,
    }
}

/// Draws the toolbar for the editor `salt`. Returns each visible part's (target name, rect), names
/// prefixed with `target_prefix` (e.g. `kanban:note-tool:` + `bold`, `style`, `more`).
pub fn rich_note_toolbar(ui: &mut Ui, salt: &str, look: &Look, icons: &ToolbarIcons, target_prefix: &str) -> Vec<(String, Rect)> {
    let info = super::info(salt).unwrap_or_default();
    let (marks, rest) = buttons(icons);
    let ctx = ui.ctx().clone();
    let targets = std::cell::RefCell::new(Vec::new());
    let button = |ui: &mut Ui, place: Place, btn: &Btn| {
        let on = lit(btn.cmd, &info);
        let r = match place {
            Place::Bar => {
                let label = if btn.icon.is_some() { "" } else { btn.word };
                ui.add(quiet_button(look, btn.icon.clone(), label, on)).on_hover_text(btn.tip)
            }
            Place::Menu => menu_row(ui, look, btn.icon.clone(), btn.tip.split(" (").next().unwrap_or(btn.tip), btn.keys, true),
        };
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, btn.name));
        if r.clicked() {
            super::request(&ctx, salt, btn.cmd);
            if place == Place::Menu {
                ui.close();
            }
        }
        targets.borrow_mut().push((format!("{target_prefix}{}", btn.name), r.rect));
    };
    let style_menu = |ui: &mut Ui, place: Place| {
        let now = info.para;
        let shown = if matches!(now, Para::Heading(_)) { now } else { Para::Normal };
        let choices = [(Para::Normal, 14.0), (Para::Heading(1), 20.0), (Para::Heading(2), 17.0), (Para::Heading(3), 15.0)];
        let add = |ui: &mut Ui| {
            for (p, size) in choices {
                let t = RichText::new(p.label()).size(size);
                let t = if p == Para::Normal { t } else { t.strong() };
                let r = ui.add(egui::Button::selectable(shown == p, t));
                if r.clicked() {
                    super::request(&ctx, salt, Cmd::Style(p));
                }
                targets.borrow_mut().push((format!("{target_prefix}style:{}", p.label().replace(' ', "-").to_lowercase()), r.rect));
            }
        };
        let r = match place {
            Place::Bar => house_dropdown(ui, look, (salt, "text-style"), 120.0, false, RichText::new(shown.label()).color(look.text), add),
            Place::Menu => {
                add(ui);
                ui.label("")
            }
        };
        let r = r.on_hover_text("Text style: Normal text or a heading");
        targets.borrow_mut().push((format!("{target_prefix}style"), r.rect));
    };
    let mut items: Vec<ToolbarItem<'_>> = Vec::new();
    for btn in &marks {
        let button = &button;
        items.push(ToolbarItem { name: btn.name, draw: Box::new(move |ui, place| button(ui, place, btn)) });
    }
    items.push(ToolbarItem { name: "style", draw: Box::new(style_menu) });
    for btn in &rest {
        let button = &button;
        items.push(ToolbarItem { name: btn.name, draw: Box::new(move |ui, place| button(ui, place, btn)) });
    }
    let out = overflow_toolbar(ui, look, salt, 0.0, icons.more.clone(), &mut items);
    drop(items);
    let mut t = targets.into_inner();
    if let Some(r) = out.more {
        t.push((format!("{target_prefix}more"), r));
    }
    t
}
