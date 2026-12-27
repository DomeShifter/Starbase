//! Card 646: Slides' toolbar: the buttons all editors share, in their order (`starbase_design::toolbar`),
//! with Slides' own between them. What doesn't fit goes into the "..." menu button by button; a button with
//! a list of its own opens it there beside its row.

use super::{
    COMPACT_ARROW_ROOM, Drive, ICON, NO, NoFile, Palette, SHOW_MENUS_ROOM, Shell, SlideApp, flat, menu_look, menu_style, params, row, row_icon,
    slide_sub, target,
};
use crate::icons;
use egui::containers::menu::{MenuConfig, SubMenu, is_in_menu};
use egui::{Align, Color32, Id, Layout, Popup, PopupCloseBehavior, Response, Ui, vec2};
use serde_json::{Value, json};
use starbase_design::toolbar::{self as bar, Tool, Zoom};
use starbase_design::ui::{Dropdown, Look, Place, SizeShown, ToolbarItem, menu_below, overflow_toolbar_by, quiet_button, tick_list};

/// What a button does.
#[derive(Clone, Copy, Debug)]
enum Does {
    /// A command and its parameters.
    Run(&'static str, &'static str),
    /// A command that puts something on or off: lit while `format.state` says so under this name.
    Switch(&'static str, &'static str),
    /// An alignment, by its name in `format.state`.
    Align(&'static str, &'static str),
    Paint,
    Comment,
    Select,
    TextBox,
    // From here on: a list.
    Zoom,
    Font,
    Size,
    Image,
    Shape,
    /// A command that takes a colour, and the word for having none.
    Colour(&'static str, Option<&'static str>),
    Weight,
    /// A sub-menu of the Slide menu.
    Slide(&'static str),
}

/// One button.
#[derive(Clone, Copy, Debug)]
struct Btn {
    shared: Option<&'static Tool>,
    name: &'static str,
    /// Empty: the button shows its name.
    icon: &'static str,
    keys: &'static str,
    /// A line stands before it.
    line: bool,
    does: Does,
}

const fn shared(line: bool, tool: &'static Tool, does: Does) -> Btn {
    Btn { shared: Some(tool), name: tool.words(), icon: tool.row.icon, keys: "", line, does }
}

const fn own(line: bool, name: &'static str, icon: &'static str, keys: &'static str, does: Does) -> Btn {
    Btn { shared: None, name, icon, keys, line, does }
}

/// The toolbar, left to right.
const BUTTONS: &[Btn] = &[
    own(false, "New slide", "add", "Ctrl+M", Does::Run("slide.new", NO)),
    shared(true, &bar::UNDO, Does::Run("edit.undo", NO)),
    shared(false, &bar::REDO, Does::Run("edit.redo", NO)),
    shared(false, &bar::PRINT, Does::Run("slides.print", NO)),
    shared(false, &bar::PAINT_FORMAT, Does::Paint),
    shared(true, &bar::ZOOM, Does::Zoom),
    own(true, "Select", "arrow_selector_tool", "", Does::Select),
    own(false, "Text box", "text_fields", "", Does::TextBox),
    own(false, "Insert image", "image", "", Does::Image),
    own(false, "Shape", "shapes", "", Does::Shape),
    own(false, "Insert table", "table", "", Does::Run("app.dialog", r#"{"id":"table"}"#)),
    shared(true, &bar::FONT, Does::Font),
    shared(true, &bar::SMALLER, Does::Run("format.shrink", NO)),
    shared(false, &bar::SIZE, Does::Size),
    shared(false, &bar::LARGER, Does::Run("format.grow", NO)),
    shared(true, &bar::BOLD, Does::Switch("format.bold", "bold")),
    shared(false, &bar::ITALIC, Does::Switch("format.italic", "italic")),
    shared(false, &bar::UNDERLINE, Does::Switch("format.underline", "underline")),
    shared(false, &bar::STRIKETHROUGH, Does::Switch("format.strikethrough", "strike")),
    shared(false, &bar::TEXT_COLOUR, Does::Colour("format.color", None)),
    shared(false, &bar::HIGHLIGHT, Does::Colour("format.highlight", Some("No Color"))),
    shared(true, &bar::LINK, Does::Run("app.dialog", r#"{"id":"hyperlink"}"#)),
    shared(false, &bar::COMMENT, Does::Comment),
    shared(true, &bar::LEFT, Does::Align("format.alignLeft", "l")),
    shared(false, &bar::CENTRE, Does::Align("format.alignCenter", "ctr")),
    shared(false, &bar::RIGHT, Does::Align("format.alignRight", "r")),
    shared(false, &bar::JUSTIFIED, Does::Align("format.justify", "just")),
    shared(true, &bar::BULLETS, Does::Switch("format.bullets", "bullets")),
    shared(false, &bar::NUMBERS, Does::Switch("format.numbering", "numbering")),
    shared(false, &bar::INDENT_LESS, Does::Run("format.outdent", NO)),
    shared(false, &bar::INDENT_MORE, Does::Run("format.indent", NO)),
    shared(false, &bar::CLEAR_FORMATTING, Does::Run("format.clear", NO)),
    own(true, "Fill colour", "format_color_fill", "", Does::Colour("shape.fill", Some("No Fill"))),
    own(false, "Border colour", "border_color", "", Does::Colour("shape.line", Some("No Outline"))),
    own(false, "Border weight", "drive_file_rename_outline", "", Does::Weight),
    own(true, "Layout", "", "", Does::Slide("Apply layout")),
    own(false, "Theme", "", "", Does::Slide("Change theme")),
    own(false, "Transition", "", "", Does::Slide("Transition")),
];

/// These leave the bar first when it gets narrow, then the others from the right. The last three came with
/// card 646: without them everything that was in the bar before stays there at every width.
const LEAVE_FIRST: [&str; 6] = ["Transition", "Theme", "Layout", bar::JUSTIFIED.words(), bar::STRIKETHROUGH.words(), bar::LINK.words()];

impl Btn {
    fn keys(&self) -> &'static str {
        self.shared.map_or(self.keys, |t| t.keys("Slides"))
    }

    /// Its name in the bar, for the tip, screen readers and the tests: "Bold (Ctrl+B)".
    fn tip(&self) -> String {
        if self.keys().is_empty() { self.name.to_string() } else { format!("{} ({})", self.name, self.keys()) }
    }

    /// Its name in the "..." menu: the one the menus have for it too.
    fn row_name(&self) -> &'static str {
        self.shared.map_or(self.name, |t| t.row.name)
    }

    fn opens(&self) -> bool {
        !matches!(self.does, Does::Run(..) | Does::Switch(..) | Does::Align(..) | Does::Paint | Does::Comment | Does::Select | Does::TextBox)
    }

    /// What the Eyedropper gives its colour back to: the same in the bar and in the "..." menu.
    fn colour_id(&self) -> Id {
        Id::unique(("slides_toolbar_colour", self.name))
    }
}

/// What every button needs while the bar is drawn.
struct Now<'a> {
    drive: Option<&'a dyn Drive>,
    pal: &'a Palette,
    look: &'static Look,
    /// Something may be changed.
    may_edit: bool,
    /// There is a presentation to look at, or it is on its way.
    readable: bool,
    /// `format.state`: the look of what is selected.
    format: Value,
    /// Something is selected.
    selected: bool,
}

impl Now<'_> {
    fn on(&self, key: &str) -> bool {
        self.format.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    fn size(&self) -> SizeShown {
        self.format.get("size").and_then(Value::as_f64).map_or(SizeShown::Default(18.0), |s| SizeShown::Size((s * 10.0).round() / 10.0))
    }

    fn font(&self) -> &str {
        self.format.get("font").and_then(Value::as_str).unwrap_or("")
    }
}

fn zoom_now(app: &SlideApp) -> Zoom {
    app.ui.zoom.map_or(Zoom::Fit, |z| Zoom::Percent((z * 100.0).round() as u32))
}

impl Shell {
    pub(super) fn toolbar(&mut self, app: &mut SlideApp, ui: &mut Ui, drive: Option<&dyn Drive>, pal: &Palette) {
        // Not grey while the file is simply on its way: that would only flash. `command` refuses then.
        let readable = !drive.is_some_and(|d| matches!(d.no_file(), Some(NoFile::Failed(_))));
        let now = Now {
            drive,
            pal,
            look: Look::pick(pal.dark),
            may_edit: readable && !drive.is_some_and(|d| d.view_only()),
            readable,
            format: self.fmt.state(app),
            selected: app.session.active().is_some_and(|d| !d.selection.shapes.is_empty()),
        };
        self.eyedropped(app, ui.ctx(), &now);
        let compact = self.compact;
        let mut flip = false;
        let mut split = (0, 0);
        // The buttons draw through one RefCell so each item's closure can borrow the window and app.
        let cell = std::cell::RefCell::new((&mut *self, &mut *app));
        let framed = bar::frame(pal.toolbar).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                flat(ui, pal);
                ui.spacing_mut().item_spacing.x = bar::GAP;
                let mut items: Vec<ToolbarItem> = BUTTONS
                    .iter()
                    .map(|b| {
                        let (cell, now) = (&cell, &now);
                        ToolbarItem {
                            name: b.name,
                            draw: Box::new(move |ui: &mut Ui, place| {
                                let mut both = cell.borrow_mut();
                                let (me, app) = &mut *both;
                                me.tool(app, ui, now, b, place);
                            }),
                        }
                    })
                    .collect();
                let first: Vec<usize> = LEAVE_FIRST.iter().filter_map(|n| BUTTONS.iter().position(|b| b.name == *n)).collect();
                let reserve = if compact { SHOW_MENUS_ROOM } else { COMPACT_ARROW_ROOM };
                let out = overflow_toolbar_by(ui, now.look, "slides-tools", reserve, &first, &mut items);
                split = (out.shown, out.hidden);
                if let Some(r) = out.more {
                    target(ui.ctx(), "toolbar:more", r);
                }
                // The right end: the compact-mode arrow ("Hide the menus").
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Card 52: in compact mode the way back is labelled ("Show menus").
                    let r = if compact {
                        ui.add(quiet_button(now.look, None, "Show menus", false).min_size(vec2(32.0, 28.0)))
                            .on_hover_text("Show the menus (Ctrl+Shift+F)")
                    } else {
                        picture_button(ui, pal, "keyboard_arrow_up", None, "Hide the menus (Ctrl+Shift+F)")
                    };
                    target(ui.ctx(), "toolbar:compact", r.rect);
                    flip = r.clicked();
                });
            });
        });
        target(ui.ctx(), "chrome:toolbar", framed.response.rect);
        self.tools_split = split;
        if flip {
            self.set_compact(!self.compact);
        }
    }

    /// One button: in the bar, or as a row of the "..." menu.
    fn tool(&mut self, app: &mut SlideApp, ui: &mut Ui, now: &Now, b: &'static Btn, place: Place) {
        if place == Place::Bar && b.line {
            bar::divider(ui, now.pal.divider);
        }
        let enabled = match b.does {
            Does::Zoom => true,
            Does::Run("slides.print", _) => now.readable,
            Does::Comment => now.may_edit || self.comment_to_read(now.drive),
            _ => now.may_edit,
        };
        ui.add_enabled_ui(enabled, |ui| {
            if (place, b.shared) == (Place::Bar, Some(&bar::SIZE)) {
                return self.size_box(app, ui, now);
            }
            let lit = lit(app, now, b);
            let r = match place {
                Place::Bar => in_bar(app, ui, now, b, lit),
                Place::Menu => {
                    bar::more_row(ui, now.look, row_icon(Some(b.icon).filter(|i| !i.is_empty()), now.pal), b.row_name(), b.keys(), lit, b.opens())
                }
            };
            target(ui.ctx(), &format!("tool:{}", b.tip()), r.rect);
            if b.opens() {
                self.list(app, ui, now, b, &r);
            } else if r.clicked() {
                self.press(app, now, b);
                if place == Place::Menu {
                    ui.close();
                }
            }
        });
    }

    fn size_box(&mut self, app: &mut SlideApp, ui: &mut Ui, now: &Now) {
        let out = starbase_design::ui::size_box(ui, now.look, now.size());
        if let Some(v) = out.chosen {
            self.run(app, now.drive, "format.size", json!({ "size": v }));
        }
        if let Some(r) = &out.response {
            target(ui.ctx(), "toolbar:size", r.rect);
        }
    }

    /// A click on a button without a list.
    fn press(&mut self, app: &mut SlideApp, now: &Now, b: &Btn) {
        use deckcraft_engine::ToolKind;
        match b.does {
            Does::Run(id, p) => self.run(app, now.drive, id, params(p)),
            Does::Switch(id, _) | Does::Align(id, _) => self.run(app, now.drive, id, json!({})),
            Does::Paint if app.session.painter.is_some() => app.session.painter = None,
            Does::Paint => self.run(app, now.drive, "format.painter", json!({})),
            Does::Comment => self.run(app, now.drive, "app.dialog", json!({"id": "comment"})),
            Does::Select => app.session.set_tool(ToolKind::Select),
            Does::TextBox => self.run(app, now.drive, "slides.textBox", json!({})),
            _ => {}
        }
    }

    /// The list a button opens: under it, or beside its row in the "..." menu.
    fn list(&mut self, app: &mut SlideApp, ui: &Ui, now: &Now, b: &Btn, r: &Response) {
        let (drive, pal, look) = (now.drive, now.pal, now.look);
        let style = || Some(menu_style(*pal));
        match b.does {
            Does::Zoom => {
                let chosen = menu_below(ui, r, style(), |ui| bar::zoom_list(ui, look, zoom_now(app), true)).and_then(|l| l.inner);
                match chosen {
                    Some(Zoom::Fit) => self.run(app, drive, "view.fit", json!({})),
                    Some(Zoom::Percent(p)) => self.run(app, drive, "view.zoom", json!({ "percent": p })),
                    None => {}
                }
            }
            Does::Font => {
                target(ui.ctx(), "toolbar:font", r.rect);
                let chosen = menu_below(ui, r, style(), |ui| {
                    let mut names: Vec<String> = Vec::new();
                    for n in deckcraft_ui_egui::ribbon::font_families(app) {
                        if !names.contains(&n) {
                            names.push(n);
                        }
                    }
                    tick_list(ui, look, 220.0, names.into_iter().map(|n| (n.clone(), n.clone(), n == now.font())))
                });
                if let Some(family) = chosen.and_then(|l| l.inner) {
                    self.run(app, drive, "format.font", json!({ "family": family }));
                }
            }
            Does::Size => {
                let chosen = menu_below(ui, r, style(), |ui| starbase_design::ui::size_list(ui, look, now.size()));
                if let Some(v) = chosen.and_then(|l| l.inner) {
                    self.run(app, drive, "format.size", json!({ "size": v }));
                }
            }
            // Upload from this computer, or pick one from the Drive (browser only).
            Does::Image => {
                menu_below(ui, r, style(), |ui| {
                    menu_look(ui, pal);
                    let from_drive = drive.is_some_and(|d| !d.desktop()).then_some(("From Drive", "slides.driveImage"));
                    for (name, id) in [Some(("Upload from computer", "app.insertPictureDialog")), from_drive].into_iter().flatten() {
                        if ui.add(row(ui, None, name, "", 240.0, pal)).clicked() {
                            self.run(app, drive, id, json!({}));
                            ui.close();
                        }
                    }
                });
            }
            Does::Shape => {
                let chosen = menu_below(ui, r, None, deckcraft_ui_egui::ribbon::shapes_gallery).and_then(|l| l.inner);
                if let Some(p) = chosen {
                    app.session.set_tool(deckcraft_engine::ToolKind::Shape { preset: p.to_string() });
                }
            }
            Does::Colour(id, none) => self.colours(app, ui, now, b, r, id, none),
            Does::Weight => {
                let widths = [0.5, 1.0, 2.0, 3.0, 4.5, 6.0].map(|w| (w, format!("{w} pt"), false));
                let chosen = menu_below(ui, r, style(), |ui| tick_list(ui, look, 90.0, widths.into_iter())).and_then(|l| l.inner);
                if let Some(w) = chosen {
                    self.run(app, drive, "shape.line", json!({ "width": w }));
                }
            }
            Does::Slide(sub) => {
                menu_below(ui, r, style(), |ui| self.menu_items(app, ui, drive, &format!("Slide › {sub}"), slide_sub(sub), pal));
            }
            _ => {}
        }
    }

    /// DeckCraft's colour grid. It stays open while its hex box is used, so a click inside doesn't close it.
    #[allow(clippy::too_many_arguments, reason = "the button's own two words beside what every list gets")]
    fn colours(&mut self, app: &mut SlideApp, ui: &Ui, now: &Now, b: &Btn, r: &Response, id: &str, none: Option<&str>) {
        let Some(scheme) = app.session.active().and_then(|d| d.doc.masters.first().map(|m| m.scheme())) else { return };
        let grid = |ui: &mut Ui| {
            deckcraft_ui_egui::eyedropper::note_open_menu(ui.ctx(), b.colour_id());
            menu_look(ui, now.pal);
            deckcraft_ui_egui::widgets::color_grid(ui, &scheme, none)
        };
        let stays = PopupCloseBehavior::CloseOnClickOutside;
        let chosen = if is_in_menu(ui) {
            SubMenu::new().config(MenuConfig::new().close_behavior(stays)).show(ui, r, grid)
        } else {
            Popup::menu(r).close_behavior(stays).show(grid)
        };
        if let Some(c) = chosen.and_then(|l| l.inner) {
            let p = match (c, id) {
                (Some(c), _) => json!({ "color": deckcraft_ui_egui::ribbon::cref_param(&c) }),
                (None, "shape.line" | "shape.fill") => json!({ "none": true }),
                (None, _) => json!({}),
            };
            self.run(app, now.drive, id, p);
        }
    }

    /// The colour the Eyedropper took goes straight to the button that asked for it. (DeckCraft's own menus
    /// open again to hand it over; a list inside the "..." menu can't.)
    fn eyedropped(&mut self, app: &mut SlideApp, ctx: &egui::Context, now: &Now) {
        for b in BUTTONS {
            if let Does::Colour(id, _) = b.does
                && deckcraft_ui_egui::eyedropper::result_waits_for(ctx, b.colour_id())
                && let Some(hex) = deckcraft_ui_egui::eyedropper::take_result(ctx)
                && now.may_edit
            {
                self.run(app, now.drive, id, json!({ "color": format!("#{hex}") }));
            }
        }
    }
}

/// Whether a button is filled: the formatting where the caret is, or the tool in hand.
fn lit(app: &SlideApp, now: &Now, b: &Btn) -> bool {
    use deckcraft_engine::ToolKind;
    match b.does {
        Does::Switch(_, key) => now.on(key),
        // No alignment set anywhere means left.
        Does::Align(_, side) => now.selected && now.format.get("align").and_then(Value::as_str).unwrap_or("l") == side,
        // Read from the engine itself: taking up a look doesn't count as a change, so `format.state` is kept.
        Does::Paint => app.session.painter.is_some(),
        Does::Select => matches!(app.session.tool.kind, ToolKind::Select),
        Does::TextBox => matches!(app.session.tool.kind, ToolKind::TextBox),
        Does::Shape => matches!(app.session.tool.kind, ToolKind::Shape { .. }),
        _ => false,
    }
}

/// The button itself, in the bar.
fn in_bar(app: &SlideApp, ui: &mut Ui, now: &Now, b: &Btn, lit: bool) -> Response {
    match b.does {
        Does::Zoom => bar::zoom_box(ui, now.look, zoom_now(app)),
        Does::Font => bar::font_box(ui, now.look, now.font()),
        Does::Slide(_) => ui.add(Dropdown::quiet(now.look, b.name).height(bar::BUTTON.y)),
        _ => picture_button(ui, now.pal, b.icon, lit.then_some(now.pal.on), &b.tip()),
    }
}

fn picture_button(ui: &mut Ui, pal: &Palette, icon: &str, on: Option<Color32>, tip: &str) -> Response {
    let tint = if ui.is_enabled() { pal.icon } else { pal.icon.gamma_multiply(0.4) };
    match icons::icon_px(icon, ICON, tint) {
        Some(img) => bar::tool_button(ui, img, on, tip),
        None => ui.add(quiet_button(Look::pick(pal.dark), None, tip, false)),
    }
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
