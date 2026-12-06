//! The tool rail (card 98 slice 1, design "B"): the editor's tools down the right edge, one open at
//! a time in the panel beside it. A dot on a tool = it has changes (hover lists them); each tool's
//! panel has a named Reset ("Reset Light") that acts at once and offers Undo in the strip.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::home) enum Tool {
    Quick,
    Crop,
    Light,
    Colour,
    Detail,
    Filters,
}

impl Tool {
    /// The rail's order.
    pub const ALL: [Tool; 6] = [Tool::Quick, Tool::Crop, Tool::Light, Tool::Colour, Tool::Detail, Tool::Filters];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Quick => "quick",
            Tool::Crop => "crop",
            Tool::Light => "light",
            Tool::Colour => "colour",
            Tool::Detail => "detail",
            Tool::Filters => "filters",
        }
    }
    /// The name back to the tool ("adjust", the old tab, opens Light).
    pub fn from_name(s: &str) -> Option<Tool> {
        Some(match s {
            "quick" => Tool::Quick,
            "crop" => Tool::Crop,
            "light" | "adjust" => Tool::Light,
            "colour" | "color" => Tool::Colour,
            "detail" => Tool::Detail,
            "filters" => Tool::Filters,
            _ => return None,
        })
    }
    pub fn label(self) -> &'static str {
        match self {
            Tool::Quick => "Quick fix",
            Tool::Crop => "Crop",
            Tool::Light => "Light",
            Tool::Colour => "Colour",
            Tool::Detail => "Detail",
            Tool::Filters => "Filters",
        }
    }
    /// The panel's title.
    pub fn title(self) -> &'static str {
        if self == Tool::Crop { "Crop & rotate" } else { self.label() }
    }
    fn icon(self) -> &'static str {
        match self {
            Tool::Quick => "auto_awesome",
            Tool::Crop => "crop",
            Tool::Light => "light_mode",
            Tool::Colour => "palette",
            Tool::Detail => "contrast",
            Tool::Filters => "photo_filter",
        }
    }
    /// The key that opens it (A also opens Light, as the old Adjust tab did).
    pub fn key(self) -> Key {
        match self {
            Tool::Quick => Key::Q,
            Tool::Crop => Key::C,
            Tool::Light => Key::L,
            Tool::Colour => Key::O,
            Tool::Detail => Key::D,
            Tool::Filters => Key::F,
        }
    }
    pub fn key_name(self) -> &'static str {
        match self {
            Tool::Quick => "Q",
            Tool::Crop => "C",
            Tool::Light => "L",
            Tool::Colour => "O",
            Tool::Detail => "D",
            Tool::Filters => "F",
        }
    }
    /// The slider group of Light and Colour.
    fn group(self) -> Option<usize> {
        match self {
            Tool::Light => Some(0),
            Tool::Colour => Some(1),
            _ => None,
        }
    }
    /// What "Reset …" says in the panel's header.
    pub fn reset_label(self) -> &'static str {
        match self {
            Tool::Quick => "Reset red eyes",
            Tool::Crop => "Reset crop",
            Tool::Light => "Reset Light",
            Tool::Colour => "Reset Colour",
            Tool::Detail => "Reset Detail",
            Tool::Filters => "Reset filter",
        }
    }
}

/// The setting the open tool is remembered in (per person, like the panel's width).
pub(super) const TOOL_SETTING: &str = "photo_edit_tool";

impl Editor {
    /// What `tool` has changed, one entry each, for the rail's dot and its hover list.
    pub(super) fn changes(&self, tool: Tool) -> Vec<String> {
        let e = &self.edits;
        match tool {
            Tool::Quick => match e.red_eye.len() {
                0 => vec![],
                1 => vec!["Red eye (1)".into()],
                n => vec![format!("Red eyes ({n})")],
            },
            Tool::Crop => {
                let mut v = vec![];
                if !e.crop.is_full() {
                    v.push("Crop".to_string());
                }
                if e.angle != 0.0 {
                    v.push(format!("Straighten {:+.1}°", e.angle));
                }
                if !e.rot90.is_multiple_of(4) {
                    v.push("Rotate".into());
                }
                if e.flip_h {
                    v.push("Flip".into());
                }
                v
            }
            Tool::Light | Tool::Colour => {
                let g = tool.group().unwrap_or(0);
                let mut v: Vec<String> = knobs()
                    .iter()
                    .filter(|k| GROUPS[g].2.contains(&k.key) && (k.get)(e) != 0.0)
                    .map(|k| format!("{} {}", k.label, shown(k.key == "exposure", (k.get)(e))))
                    .collect();
                if tool == Tool::Light && !e.curve.is_identity() {
                    v.push("Curve".into());
                }
                if tool == Tool::Colour {
                    let bands = starbase_photo_edit::BANDS.iter().zip(e.mix.0).filter(|(_, m)| !m.is_zero());
                    v.extend(bands.map(|(b, _)| format!("Colour mix {}", b.label)));
                }
                v
            }
            Tool::Detail => detail_knobs()
                .iter()
                .filter(|k| (k.get)(e) != (k.get)(&Edits::default()))
                .map(|k| format!("{} {}", k.label, detail_shown(k.key, (k.get)(e))))
                .collect(),
            Tool::Filters => e
                .filter
                .map(|f| {
                    let label = FILTERS.iter().find(|(n, _)| *n == name_of(f.name)).map_or("Filter", |(_, l)| l);
                    vec![format!("{label} {}", (f.amount * 100.0).round() as i32)]
                })
                .unwrap_or_default(),
        }
    }

    /// Puts one tool's changes back at once (one undo step) and says so in the strip with Undo.
    pub fn reset_tool(&mut self, tool: Tool) {
        if self.changes(tool).is_empty() {
            return;
        }
        match tool {
            Tool::Quick => {
                self.edits.red_eye.clear();
                self.red_eye_on = false;
            }
            Tool::Crop => {
                self.edits.crop = Crop::FULL;
                self.edits.angle = 0.0;
                self.edits.rot90 = 0;
                self.edits.flip_h = false;
            }
            Tool::Light | Tool::Colour => {
                let g = tool.group().unwrap_or(0);
                for k in knobs().iter().filter(|k| GROUPS[g].2.contains(&k.key)) {
                    (k.set)(&mut self.edits, 0.0);
                }
                if tool == Tool::Colour {
                    self.edits.mix = Default::default();
                }
                if tool == Tool::Light {
                    self.edits.curve = Default::default();
                    self.curve_point = None;
                }
            }
            Tool::Detail => {
                let d = Edits::default();
                for k in detail_knobs() {
                    (k.set)(&mut self.edits, (k.get)(&d));
                }
            }
            Tool::Filters => self.edits.filter = None,
        }
        self.settle(false);
        self.error = None;
        self.message = Some(format!("{} put back to the original.", tool.label()));
        self.undo_link = true;
    }

    /// Opens `tool` in the panel and remembers it for next time.
    pub(super) fn open_tool(&mut self, tool: Tool, store: Option<&Backend>) {
        if self.tab != tool {
            self.tab = tool;
            self.red_eye_on = self.red_eye_on && tool == Tool::Quick;
            self.picking = self.picking && tool == Tool::Colour;
            if let Some(s) = store {
                s.set_setting(TOOL_SETTING, tool.name());
            }
        }
    }

    /// The rail down the right edge.
    pub(super) fn rail_ui(&mut self, ui: &mut Ui, rail: Rect, store: &Backend) {
        let items: Vec<starbase_design::ui::RailItem> = Tool::ALL
            .iter()
            .map(|t| {
                let icon = t.icon();
                starbase_design::ui::RailItem {
                    label: t.label().into(),
                    icon: Some(Box::new(move |c| crate::icons::icon_in(icon, c))),
                    changes: self.changes(*t),
                    key: t.key_name().into(),
                }
            })
            .collect();
        let current = Tool::ALL.iter().position(|t| *t == self.tab).unwrap_or(2);
        let out = starbase_design::ui::tool_rail(ui, &starbase_design::ui::Look::DARK, rail, &items, current);
        house::target(ui.ctx(), "photo_edit:rail", rail);
        for (t, r) in Tool::ALL.iter().zip(&out.rects) {
            house::target(ui.ctx(), &format!("photo_edit:tool:{}", t.name()), *r);
        }
        if let Some(i) = out.clicked {
            self.open_tool(Tool::ALL[i], Some(store));
        }
    }

    /// The panel beside the rail: the open tool's title with its Reset, then its controls.
    pub(super) fn panel_ui(&mut self, ui: &mut Ui, area: Rect) {
        let look = starbase_design::ui::Look::DARK;
        let mut open = true;
        let tool = self.tab;
        let sp = starbase_design::ui::side_panel(ui, &look, PANEL_ID, "", area, &mut open, |ui| {
            house::form_style(ui);
            let mut reset = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new(tool.title()).size(house::TITLE).color(theme::text()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let r = ui.add_enabled(!self.changes(tool).is_empty(), house::link(tool.reset_label()));
                    house::target(ui.ctx(), &format!("photo_edit:tool_reset:{}", tool.name()), r.rect);
                    if tool == Tool::Crop {
                        house::target(ui.ctx(), "photo_edit:reset_crop", r.rect);
                    }
                    reset = r.clicked();
                });
            });
            if reset {
                self.reset_tool(tool);
            }
            ui.add_space(house::S);
            let so = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - house::SCROLL_ROOM);
                match tool {
                    Tool::Quick => self.quick_panel(ui),
                    Tool::Crop => self.crop_panel(ui),
                    Tool::Light => self.group_panel(ui, 0),
                    Tool::Colour => self.colour_panel(ui),
                    Tool::Detail => self.detail_panel(ui),
                    Tool::Filters => self.filters_panel(ui),
                }
                // Room under the last control so it never sits against the panel's edge.
                ui.add_space(house::XL);
            });
            // How far the panel's content runs past its height (> 0 = it scrolls), for the test hook.
            self.panel_overflow = so.content_size.y - so.inner_rect.height();
        });
        house::target(ui.ctx(), "photo_edit:panel", sp.rect);
        let _ = open;
    }
}

/// A heading inside a tool's panel: capitals at 12 px (the house CAPS is 11 px, too small here).
pub(super) fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).size(house::NOTE).color(theme::text_dim()).strong());
    ui.add_space(house::XS);
}
