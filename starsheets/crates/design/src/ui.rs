//! Ready-made egui pieces (card #70): page and section titles, the two button kinds, text and
//! search fields, list rows and the empty state. They take every size, gap, corner and colour from
//! this crate's tokens, so a page built from them can't drift from the design guide.
//!
//! Each piece takes a [`Look`]: [`Look::LIGHT`] or [`Look::DARK`]. The app picks one from its own
//! dark-mode switch (Sheets: `theme::look()`). Only built with the `egui` feature, so the rest of
//! the crate stays free of egui.
//!
//! `testing`'s design-blocks check (`blocks_check.rs`) fails when new app code sizes text by hand or
//! builds raw buttons / text boxes instead of using these.

use crate::current::{house, radius, size, space, text};
use crate::half_written::Kept;
use egui::{Color32, CornerRadius, Frame, Margin, Rect, Response, RichText, Sense, Stroke, Ui, vec2};

#[cfg(test)]
mod browser_frames;
#[cfg(test)]
mod browser_frames_tests;
#[cfg(test)]
mod pill_tests;
mod side_panel;
pub use side_panel::*;
mod access;
pub use access::*;
mod big_dialog;
mod in_order;
mod pick_dialog;
pub use big_dialog::*;
pub use pick_dialog::*;
mod beside_text;
#[cfg(feature = "settings")]
mod corrections;
#[cfg(feature = "settings")]
mod custom_colour;
mod details_window;
mod dialog_scroll;
mod dictionary;
mod page_dark;
mod setting_rows;
mod settings_frame;
mod settings_window;
mod spelling_section;
#[cfg(feature = "settings")]
mod units;
pub mod word_menu;
#[cfg(feature = "settings")]
pub use corrections::*;
#[cfg(feature = "settings")]
pub use custom_colour::*;
pub use details_window::*;
pub use dialog_scroll::*;
pub use dictionary::*;
pub use page_dark::*;
pub use setting_rows::*;
pub use settings_frame::*;
pub use settings_window::*;
pub use spelling_section::*;
#[cfg(feature = "settings")]
pub use units::*;
pub mod message_bar;
pub use message_bar::{Message, MessageBarOut, message_bar};
mod fold_row;
mod form_fields;
pub use fold_row::*;
pub use form_fields::*;
mod list_heading;
pub use list_heading::*;
pub mod find_step;
pub use find_step::{FindStepLook, FindStepOut, MATCH_TIPS, find_step_row};
mod print_screen;
pub use print_screen::*;
mod proof_panel;
pub use proof_panel::*;
mod selection_bar;
pub use selection_bar::*;
mod view_bar;
pub use view_bar::*;
pub mod borders;
pub mod dropdown;
mod page_picture;
pub mod section_head;
pub use borders::{
    BorderButtons, BorderLine, BorderPick, BorderPreview, LineKind, PreviewPara, PreviewSpan, SIDE_NAMES, border_buttons, border_preview,
    colour_grid, colour_grid_width, line_choices, paint_border_line,
};
pub use dropdown::{ARROW_W, Dropdown, dropdown_button, dropdown_menu, list_below, menu_below, paint_dropdown_arrow};
pub use page_picture::{PageShape, Shares, page_picture, page_picture_columns};
mod scroll_bars;
pub use scroll_bars::*;
pub mod find_bar;
pub use find_bar::{FindAsked, FindBar, FindBarIcons, FindBarOut, FindBarParts, FindBoxes, FindKeys, find_box_id};
pub mod size_box;
pub mod step_box;
mod tick_list;
pub use tick_list::tick_list;
#[cfg(test)]
mod step_box_tests;
pub use section_head::{HeadIcons, HeadItem, HeadSelection, SectionHead, SectionHeadOut, section_head, sort_pill, toggle_switch, view_pill};
pub use size_box::{SIZE_BOX_LABEL, SizeBoxOut, SizeShown, size_box, size_list};
pub use step_box::{StepBox, StepBoxOut, step_box};
pub mod folder_picker;
pub use folder_picker::*;
pub mod pages;
pub use pages::*;
pub mod chip;
mod grip;
pub mod new_button;
pub mod not_open;
pub mod photo_stack;
pub use new_button::{NEW_BUTTON_HEIGHT, new_button, new_button_layout};
mod info_card;
pub mod inline_message;
mod keyboard;
pub use keyboard::keep_keys;
mod marked_words;
pub use inline_message::{MessageTone, inline_message, warning_colour};
pub mod copy_words;
pub use copy_words::{CopyAnswer, CopyEnd, CopyRun, CopyStop, copy_end_words, copy_question, copy_run_words, copy_runs_words};
pub mod job_bar;
pub use job_bar::{
    BigKind, JobBar, JobBarOut, JobKind, JobRow, JobState, big_move_failure, big_move_words, big_moves_bar, big_row_words, gb_words, job_bar,
    job_bar_above, job_bar_width, job_words,
};
#[cfg(test)]
mod dialog_fill_tests;
pub mod drive_move;
pub mod editor_new;
pub mod folder_browse;
pub mod move_file;
#[cfg(test)]
mod move_file_tests;
pub mod new_dialog;
#[cfg(test)]
mod new_dialog_tests;
pub mod people_here;
#[cfg(test)]
mod people_here_tests;
pub mod people_picker;
#[cfg(test)]
mod people_picker_tests;
pub use people_here::{CIRCLES, Here, others_here, people_here};
pub mod person_name;
#[cfg(test)]
mod window_still_tests;
pub use person_name::{PersonName, person_line, person_name};
pub mod menu_choices;
pub use menu_choices::{MenuChoice, menu_choices};
#[cfg(feature = "history-client")]
pub mod place_move;
#[cfg(test)]
mod shared_parts_f_tests;
pub mod shortcuts;
pub use shortcuts::*;
pub mod character_picker;
pub mod curve_box;
pub mod date_rail;
#[cfg(test)]
mod menu_words_tests;
pub mod mini_map;
#[cfg(test)]
mod pointer_check;
#[cfg(test)]
mod pointer_check_tests;
#[cfg(test)]
mod pointer_words_tests;
pub mod share_answers;
pub mod share_dialog;
pub mod share_notice;
pub mod share_notice_editor;
pub mod share_public;
#[cfg(test)]
mod share_rows_tests;
pub mod share_wire;
pub mod slider;
pub mod swatch_row;
pub mod tool_rail;
pub use curve_box::{CurveBoxOut, curve_box};
pub use mini_map::{MINI_MAP_WIDTH, MiniMapOut, mini_map, mini_map_size};
pub use slider::{DARK_RAIL, Fill, Slider, slider_row};
pub use swatch_row::{SWATCH_ROW_HEIGHT, Swatch, SwatchRowOut, swatch_row};
#[cfg(feature = "history-client")]
pub mod version_client;
pub use tool_rail::{RailItem, RailOut, TOOL_RAIL_WIDTH, TOOL_RAIL_WIDTH_NARROW, tool_rail, tool_rail_width};
/// Card 113: the one comment box with the "@" list (Sheets, Docs, Slides).
pub mod comment_composer;
#[cfg(test)]
mod comment_composer_tests;
/// Card 113: the one comment thread card (Sheets, Docs, Slides).
pub mod comment_thread;
#[cfg(test)]
mod comment_thread_tests;
pub mod version_history;
pub use chip::{
    ChipIcon, ChipTone, LABEL_COLOURS, Tag, TagColour, due_chip, icon_chip, label_chip, label_chip_removable, label_colour_swatches, label_colours,
    tag_chip, tag_colour_button, tag_look, tag_width,
};
pub use grip::grip_dots;
pub use info_card::{NoteCardOut, info_card, note_card};
pub use marked_words::words_selected;
pub mod calendar;
pub use calendar::{Calendar, CalendarOut, calendar};
pub mod suggest_list;
pub use suggest_list::{SuggestOut, SuggestRow, match_order, suggest_keys, suggest_list, suggest_list_with};

pub(crate) const fn rgb(hex: crate::Hex) -> Color32 {
    let [r, g, b] = crate::parts(hex);
    Color32::from_rgb(r, g, b)
}

/// A `deep_space::shadow` token as an egui shadow (black at the token's alpha).
pub(crate) fn shadow_of(s: crate::deep_space::Shadow) -> egui::epaint::Shadow {
    egui::epaint::Shadow { offset: [0, s.y], blur: s.blur, spread: 0, color: Color32::from_black_alpha(s.alpha) }
}

/// An outlined box raised by the card shadow: the one "Take a note…"-style input box (fill,
/// 1 px edge, panel radius, elevation-1 shadow, 16 x 12 inside). Card 125: Notes asks for it here
/// instead of drawing its own radius, shadow and colour.
pub fn raised_box(fill: Color32, edge: Color32) -> egui::Frame {
    egui::Frame::NONE
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, edge))
        .corner_radius(egui::CornerRadius::same(radius::PANEL))
        .inner_margin(egui::Margin::symmetric(space::L as i8, space::M as i8))
        .shadow(shadow_of(crate::deep_space::shadow::MENU))
}

/// The colours the pieces use, light or dark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Titles, labels, typed text.
    pub text: Color32,
    /// Hints, placeholders, second lines.
    pub dim: Color32,
    /// Main button fill and secondary button text.
    pub accent: Color32,
    /// Text on the main button.
    pub on_accent: Color32,
    /// Field and secondary button background.
    pub card: Color32,
    /// Background of every dialog frame (confirm, pick, Share, folder picker, big dialogs): the one
    /// [`crate::deep_space::dialog_bg`] token, so all dialogs and the app switcher match (card 293 S1).
    pub dialog: Color32,
    /// Field and secondary button outline.
    pub edge: Color32,
    /// List row under the pointer.
    pub hover: Color32,
    /// List row that is picked.
    pub selected: Color32,
    /// Destructive actions: the "Move to bin" menu row, the "Delete forever" button.
    pub danger: Color32,
}

impl Look {
    pub const LIGHT: Look = Look {
        text: rgb(crate::current::sheets::TEXT),
        dim: rgb(crate::current::sheets::TEXT_DIM),
        accent: rgb(crate::deep_space::LIGHT.fill),
        on_accent: rgb(crate::deep_space::LIGHT.on),
        card: rgb(crate::current::sheets::CARD),
        dialog: rgb(crate::deep_space::dialog_bg(false)),
        edge: rgb(crate::current::sheets::BOX),
        hover: rgb(crate::current::sheets::MENU_HOVER),
        selected: rgb(house::SELECTED),
        danger: rgb(house::DELETE),
    };

    pub const DARK: Look = Look {
        text: rgb(crate::current::sheets::dark::TEXT),
        dim: rgb(crate::current::sheets::dark::TEXT_DIM),
        accent: rgb(crate::deep_space::DARK.fill),
        on_accent: rgb(crate::deep_space::DARK.on),
        card: rgb(crate::current::sheets::dark::CARD),
        dialog: rgb(crate::deep_space::dialog_bg(true)),
        edge: rgb(crate::current::sheets::dark::EDGE),
        hover: rgb(crate::current::sheets::dark::MENU_HOVER),
        selected: rgb(crate::current::sheets::dark::DRIVE_SELECTION),
        danger: rgb(DANGER_DARK),
    };

    /// This look with another outline (the public viewer's Download button uses the palette's outline
    /// grey): everything else still follows the shared look, so a change to it reaches the copy.
    pub const fn with_edge(self, edge: Color32) -> Look {
        Look { edge, ..self }
    }

    /// [`Look::DARK`] when `dark`, else [`Look::LIGHT`].
    pub const fn pick(dark: bool) -> &'static Look {
        if dark { &Look::DARK } else { &Look::LIGHT }
    }
}

/// The destructive red on a dark background (lighter, so it reads on the dark card).
const DANGER_DARK: crate::Hex = 0xF28B82;

/// Text size of a page title (Photos, Albums, Kanban boards…).
pub const PAGE_TITLE: f32 = text::TITLE;
/// Text size of a section title inside a page.
pub const SECTION_TITLE: f32 = text::SEARCH;
/// Smallest width of a button, so short labels still make a comfortable target.
pub const BUTTON_MIN_WIDTH: f32 = 88.0;
/// Height of a [`list_row`]: the comfortable 40 px of the guide (36-44 px), not the dense grid row.
pub const LIST_ROW_HEIGHT: f32 = 40.0;
/// Height of a [`menu_row`] (guide section 8).
pub const MENU_ROW_HEIGHT: f32 = 32.0;
/// Side padding of a menu row, and the gap between a menu's edge and anything in it.
pub const MENU_INSET: f32 = 16.0;
/// Corner radius of a dialog box ([`confirm_dialog`]).
pub const DIALOG_RADIUS: u8 = 12;
/// Size of the icon at the start of a menu row or quiet button.
pub const ICON_SIZE: f32 = 20.0;

/// The pointer rule (James, 24 Dec 2026, card 578): titles, labels, notes, headings and buttons show the
/// arrow and cannot be selected. Every app calls this with its look, at least once. Sentences (messages,
/// explanations, errors) are drawn with [`sentence`] and can be copied, as can what is marked with
/// [`copyable`]. Costs one look at the style when it is already so.
pub fn arrow_over_words(ctx: &egui::Context) {
    ctx.plugin_or_default::<marked_words::Marks>();
    if ctx.global_style().interaction.selectable_labels {
        ctx.all_styles_mut(|s| s.interaction.selectable_labels = false);
    }
}

/// Words meant to be copied: comments, addresses, codes, error messages, a file's details. They show the
/// text cursor and can be selected.
pub fn copyable(words: impl Into<egui::WidgetText>) -> egui::Label {
    egui::Label::new(words).selectable(true)
}

/// A sentence in a window: a message, an explanation, an error. Copyable without being marked, so nobody
/// has to remember it; a title, a label, a note or a heading has its own part and is not.
pub fn sentence(ui: &mut Ui, look: &Look, words: &str) -> Response {
    ui.add(copyable(RichText::new(words).size(text::BODY).color(look.text)))
}

/// [`sentence`] in the dim colour, under a dialog's title.
pub(crate) fn dim_sentence(ui: &mut Ui, look: &Look, words: &str) -> Response {
    ui.add(copyable(RichText::new(words).size(text::BODY).color(look.dim)))
}

/// The title of a page: one per page, top left, [`PAGE_TITLE`] size.
pub fn page_title(ui: &mut Ui, look: &Look, title: &str) -> Response {
    ui.label(RichText::new(title).size(PAGE_TITLE).color(look.text))
}

/// The title of a section inside a page, [`SECTION_TITLE`] size, bold.
pub fn section_title(ui: &mut Ui, look: &Look, title: &str) -> Response {
    ui.label(RichText::new(title).font(crate::header::bold(ui.ctx(), SECTION_TITLE)).color(look.text))
}

/// A section title with its icon in front (the "Sign-in and security" window's "Password" with a
/// key, card 215): the icon at 18 px, a [`space::XS`] gap, then [`section_title`].
pub fn section_title_icon(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'_>>, title: &str) -> Response {
    ui.horizontal(|ui| {
        if let Some(i) = icon {
            ui.add(i.fit_to_exact_size(vec2(18.0, 18.0)));
            ui.add_space(space::XS);
        }
        section_title(ui, look, title)
    })
    .inner
}

/// A group heading inside a page or picker with its count muted beside it ("Faces 214", "Not
/// named yet 3", "Photos"): the title in [`text::BODY`], the note in [`text::NOTE`]
/// [`Look::dim`] (left out when empty), then a [`space::XS`] gap before the group.
pub fn group_heading(ui: &mut Ui, look: &Look, title: &str, note: &str) -> Response {
    let r = ui
        .horizontal(|ui| {
            // A window's first frame, which only measures, makes the row as low as its words; then it grew.
            ui.set_min_height(ui.spacing().interact_size.y);
            ui.label(RichText::new(title).size(text::BODY).color(look.text));
            if !note.is_empty() {
                ui.label(RichText::new(note).size(text::NOTE).color(look.dim));
            }
        })
        .response;
    ui.add_space(space::XS);
    r
}

/// The main button of a page or dialog: an accent pill with light text, the label exactly in the
/// middle (painted at the pill's centre, not laid out from the left). One per place.
pub fn primary_button(look: &Look, label: &str) -> Pill {
    Pill {
        label: label.to_string(),
        fill: look.accent,
        text: look.on_accent,
        stroke: Stroke::NONE,
        off: look.dim,
        min: None,
        icon: None,
        painted: None,
        height: None,
        bare: false,
        font: None,
    }
}

/// The red button of a confirm dialog ("Delete forever"): like [`primary_button`] in
/// [`Look::danger`].
pub fn danger_button(look: &Look, label: &str) -> Pill {
    Pill {
        label: label.to_string(),
        fill: look.danger,
        text: look.on_accent,
        stroke: Stroke::NONE,
        off: look.dim,
        min: None,
        icon: None,
        painted: None,
        height: None,
        bare: false,
        font: None,
    }
}

/// Any other button: a card-coloured pill with an outline and accent text, label centred.
pub fn secondary_button(look: &Look, label: &str) -> Pill {
    Pill {
        label: label.to_string(),
        fill: look.card,
        text: look.accent,
        stroke: Stroke::new(1.0, look.edge),
        off: look.dim,
        min: None,
        icon: None,
        font: None,
        painted: None,
        height: None,
        bare: false,
    }
}

/// An outlined pill in the plain text colour, no fill ("▶ Slideshow" beside Share, card 170
/// mockup `.act`): for an action that should not shout in the accent colour.
pub fn plain_button(look: &Look, label: &str) -> Pill {
    Pill { fill: Color32::TRANSPARENT, text: look.text, ..secondary_button(look, label) }
}

/// A pill button from [`primary_button`] / [`secondary_button`]; add it with `ui.add` or
/// `ui.add_enabled` (disabled = greyed fill and text).
#[must_use = "add it with ui.add(…)"]
pub struct Pill {
    label: String,
    fill: Color32,
    text: Color32,
    stroke: Stroke,
    off: Color32,
    min: Option<egui::Vec2>,
    icon: Option<egui::Image<'static>>,
    /// The text font; `None` = the proportional font at BODY.
    font: Option<egui::FontId>,
    painted: Option<fn(&Ui, Rect, Color32)>,
    /// Exact height (the top bar's 32 px controls) instead of the 36 px button height.
    height: Option<f32>,
    /// The icon alone, in a square button: the label is only its name.
    bare: bool,
}

impl Pill {
    /// Draw the label in this font (the account menu pins the header font, so Docs and Slides match Drive).
    pub fn font(mut self, font: egui::FontId) -> Self {
        self.font = Some(font);
        self
    }

    /// At least this size instead of [`BUTTON_MIN_WIDTH`] x the button height (a row of
    /// equal-width buttons, a button that may be narrower than the usual minimum).
    pub fn min_size(mut self, min: egui::Vec2) -> Self {
        self.min = Some(min);
        self
    }

    /// Exactly this tall (the top bar's controls are `topbar::CONTROL_H`, shorter than a dialog button).
    pub fn exact_height(mut self, h: f32) -> Self {
        self.height = Some(h);
        self
    }

    /// An icon before the label (Share with its icon), [`ICON_SIZE`] square.
    pub fn icon(mut self, icon: Option<egui::Image<'static>>) -> Self {
        self.icon = icon;
        self
    }

    /// A painted icon before the label (the design crate's own icons, e.g. [`view_bar::link_icon`]),
    /// [`ICON_SIZE`] square, in the label's colour.
    pub fn painted_icon(mut self, paint: fn(&Ui, Rect, Color32)) -> Self {
        self.painted = Some(paint);
        self
    }

    /// The icon instead of the label, in a square button (the three dots). The label stays the
    /// button's name.
    pub fn icon_only(mut self, icon: egui::Image<'static>) -> Self {
        self.icon = Some(icon);
        self.bare = true;
        self
    }

    /// Another fill (a lit filter pill).
    pub fn fill(mut self, fill: Color32) -> Self {
        self.fill = fill;
        self
    }

    /// The label on the button.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The width this button will take in `ui` (to decide whether a row of buttons still fits).
    pub fn width(&self, ui: &Ui) -> f32 {
        if self.bare {
            return size::BUTTON_HEIGHT;
        }
        let font = self.font.clone().unwrap_or_else(|| ui_font(ui.style(), text::BODY));
        let galley = ui.painter().layout_no_wrap(self.label.clone(), font, self.text);
        let min = self.min.unwrap_or(vec2(BUTTON_MIN_WIDTH, size::BUTTON_HEIGHT));
        let icon = if self.icon.is_some() || self.painted.is_some() { ICON_SIZE + space::XS } else { 0.0 };
        (galley.size().x + icon + 2.0 * space::L).max(min.x)
    }
}

impl egui::Widget for Pill {
    fn ui(self, ui: &mut Ui) -> Response {
        let font = self.font.clone().unwrap_or_else(|| ui_font(ui.style(), text::BODY));
        let colour = if ui.is_enabled() { self.text } else { self.off };
        let galley = ui.painter().layout_no_wrap(self.label.clone(), font, colour);
        let min = self.min.unwrap_or(vec2(BUTTON_MIN_WIDTH, size::BUTTON_HEIGHT));
        let width = self.width(ui);
        let (rect, response) = ui.allocate_exact_size(vec2(width, self.height.unwrap_or_else(|| size::BUTTON_HEIGHT.max(min.y))), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &self.label));
        if ui.is_rect_visible(rect) {
            let enabled = ui.is_enabled();
            let fill = if !enabled {
                self.off.gamma_multiply(0.25)
            } else if response.is_pointer_button_down_on() {
                self.fill.gamma_multiply(0.8)
            } else if response.hovered() {
                self.fill.gamma_multiply(0.9)
            } else {
                self.fill
            };
            // egui already fades a disabled ui; the greyed fill and text are the disabled look, so
            // paint them at full strength (a faded grey on grey was nearly invisible in light).
            let mut painter = ui.painter().clone();
            painter.set_opacity(1.0);
            let painter = &painter;
            painter.rect(rect, CornerRadius::same(radius::BUTTON), fill, self.stroke, egui::StrokeKind::Inside);
            if let (true, Some(icon)) = (self.bare, &self.icon) {
                icon.clone().tint(colour).paint_at(ui, Rect::from_center_size(rect.center(), vec2(ICON_SIZE, ICON_SIZE)));
                return response;
            }
            let icon_w = if self.icon.is_some() || self.painted.is_some() { ICON_SIZE + space::XS } else { 0.0 };
            let pos = rect.center() - galley.size() / 2.0 + vec2(icon_w / 2.0, 0.0);
            if let Some(icon) = &self.icon {
                let at = egui::Rect::from_center_size(egui::pos2(pos.x - space::XS - ICON_SIZE / 2.0, rect.center().y), vec2(ICON_SIZE, ICON_SIZE));
                icon.clone().tint(colour).paint_at(ui, at);
            }
            if let Some(paint) = self.painted {
                let at = egui::Rect::from_center_size(egui::pos2(pos.x - space::XS - ICON_SIZE / 2.0, rect.center().y), vec2(ICON_SIZE, ICON_SIZE));
                paint(ui, at, colour);
            }
            painter.galley(pos, galley, colour);
        }
        response
    }
}

/// The frame around a field: card fill, an outline (accent and thicker while typing), rounded,
/// padded [`space::M`] at the sides.
fn field_frame(look: &Look, focused: bool, corner: u8) -> Frame {
    let stroke = if focused { Stroke::new(2.0, look.accent) } else { Stroke::new(1.0, look.edge) };
    // The thicker focus ring takes its extra pixel from the padding, so focusing a field never
    // moves what is below it (a click that ends typing lands where it was aimed).
    let less = if focused { 1 } else { 0 };
    Frame::new()
        .fill(look.card)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(corner))
        .inner_margin(Margin::symmetric(space::M as i8 - less, space::XS as i8 - less))
}

fn framed_field(ui: &mut Ui, look: &Look, edit: egui::TextEdit<'_>, id: egui::Id, font: f32, hint: &str, corner: u8) -> Response {
    framed_field_icon(ui, look, edit, id, font, hint, corner, None, None, false)
}

#[allow(clippy::too_many_arguments)]
fn framed_field_icon(
    ui: &mut Ui,
    look: &Look,
    edit: egui::TextEdit<'_>,
    id: egui::Id,
    font: f32,
    hint: &str,
    corner: u8,
    icon: Option<egui::Image<'static>>,
    paint: Option<fn(&Ui, Rect, Color32)>,
    filled: bool,
) -> Response {
    let focused = ui.memory(|m| m.has_focus(id));
    let mut frame = field_frame(look, focused, corner);
    if filled {
        // The dialog search box of the mockups: a grey fill, no outline until it has the focus.
        frame = frame.fill(look.hover);
        if !focused {
            frame = frame.stroke(Stroke::NONE).inner_margin(Margin::symmetric(space::M as i8, space::XS as i8));
        }
    }
    frame
        .show(ui, |ui| {
            ui.set_min_height(size::FIELD_HEIGHT - 2.0 * space::XS);
            if icon.is_none() && paint.is_none() {
                return named(&ui.ctx().clone(), ui.add(edit_of(edit, id, font, ui_font(ui.style(), font).family, look, hint)), hint);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                if let Some(icon) = icon {
                    ui.add(icon.tint(look.dim).fit_to_exact_size(vec2(ICON_SIZE, ICON_SIZE)));
                } else if let Some(paint) = paint {
                    let (r, _) = ui.allocate_exact_size(vec2(ICON_SIZE, ICON_SIZE), Sense::hover());
                    paint(ui, r, look.dim);
                }
                named(&ui.ctx().clone(), ui.add(edit_of(edit, id, font, ui_font(ui.style(), font).family, look, hint)), hint)
            })
            .inner
        })
        .inner
}

/// Gives a text box its accessible name (its hint), so screen readers and kittest can find it by label.
fn named(ctx: &egui::Context, response: Response, hint: &str) -> Response {
    if !hint.is_empty() {
        ctx.accesskit_node_builder(response.id, |node| node.set_label(hint));
    }
    response
}

fn edit_of<'t>(edit: egui::TextEdit<'t>, id: egui::Id, font: f32, family: egui::FontFamily, look: &Look, hint: &str) -> egui::TextEdit<'t> {
    edit.id(id)
        .frame(Frame::NONE)
        .font(egui::FontId::new(font, family))
        .text_color(look.text)
        .hint_text(RichText::new(hint).size(font).color(look.dim))
        .desired_width(f32::INFINITY)
        .align(egui::Align2::LEFT_CENTER)
}

/// The text box's own id in a [`text_field`] drawn next in `ui`.
pub fn text_field_id(ui: &Ui, id_salt: &str) -> egui::Id {
    ui.scope_id().with(("starbase_field", id_salt))
}

/// A one-line text field: rounded, padded, [`text::BODY`] text, the placeholder in the dim colour. `value` says
/// what becomes of the words ([`crate::half_written`]).
/// `id_salt` keeps two fields on one page apart. Returns the text box's response.
pub fn text_field(ui: &mut Ui, look: &Look, id_salt: &str, value: &mut dyn Kept, hint: &str) -> Response {
    let id = text_field_id(ui, id_salt);
    framed_field(ui, look, egui::TextEdit::singleline(value.buffer()), id, text::BODY, hint, radius::FIELD)
}

/// [`text_field`] for a password: the typed text shows as dots.
pub fn password_field(ui: &mut Ui, look: &Look, id_salt: &str, value: &mut dyn Kept, hint: &str) -> Response {
    let id = ui.scope_id().with(("starbase_field", id_salt));
    framed_field(ui, look, egui::TextEdit::singleline(value.buffer()).password(true), id, text::BODY, hint, radius::FIELD)
}

/// A text box that grows with what is typed (a note, a comment): like [`text_field`], several lines.
pub fn text_area(ui: &mut Ui, look: &Look, id_salt: &str, value: &mut dyn Kept, hint: &str) -> Response {
    text_area_rows(ui, look, id_salt, value, hint, 1)
}

/// [`text_area`], at least `rows` lines high from the start.
pub fn text_area_rows(ui: &mut Ui, look: &Look, id_salt: &str, value: &mut dyn Kept, hint: &str, rows: usize) -> Response {
    let id = ui.scope_id().with(("starbase_area", id_salt));
    framed_area(ui, look, egui::TextEdit::multiline(value.buffer()).desired_rows(rows), id, hint)
}

fn framed_area(ui: &mut Ui, look: &Look, edit: egui::TextEdit<'_>, id: egui::Id, hint: &str) -> Response {
    let focused = ui.memory(|m| m.has_focus(id));
    let shown = field_frame(look, focused, radius::PANEL).show(ui, |ui| {
        ui.set_min_height(size::FIELD_HEIGHT - 2.0 * space::XS);
        // The first line stands at the top of a box with room for more.
        let edit = edit_of(edit, id, text::BODY, ui_font(ui.style(), text::BODY).family, look, hint).align(egui::Align2::LEFT_TOP);
        named(&ui.ctx().clone(), ui.add(edit), hint)
    });
    shown.inner
}

/// A one-line text field that fills exactly `rect` (a name typed in place on a tile): the house
/// frame, fill and focus ring, the text clipped inside it. Nothing is allocated in `ui`'s layout,
/// so a wrapped grid keeps every tile (and every row) where it was while someone types. `id` is
/// the text box's own id; `font` its text size. The response's rect is the whole field.
pub fn line_field_at(ui: &mut Ui, look: &Look, rect: Rect, value: &mut dyn Kept, id: egui::Id, font: f32, hint: &str) -> Response {
    let edit = egui::TextEdit::singleline(value.buffer());
    let focused = ui.memory(|m| m.has_focus(id));
    let stroke = if focused { Stroke::new(2.0, look.accent) } else { Stroke::new(1.0, look.edge) };
    ui.painter().rect(rect, CornerRadius::same(radius::FIELD), look.card, stroke, egui::StrokeKind::Inside);
    let inner = rect.shrink2(vec2(space::S, 0.0));
    let layout = egui::Layout::centered_and_justified(egui::Direction::TopDown);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(layout));
    child.set_clip_rect(inner.intersect(ui.clip_rect()));
    let mut r = named(
        &ui.ctx().clone(),
        child.add(edit_of(edit, id, font, ui_font(child.style(), font).family, look, hint).margin(Margin::ZERO).desired_width(inner.width())),
        hint,
    );
    r.rect = rect;
    r.interact_rect = rect;
    r
}

/// True while another window lies over this one (a question, the sign-in box). A box that asks for the
/// keyboard by itself must not do so then: it would take the letters typed above it ([`keep_keys`] sees to it).
pub fn is_covered(ui: &Ui) -> bool {
    let layer = ui.layer_id();
    let page = ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::unique(PAGE_COVERED))).unwrap_or(false);
    page || !ui.ctx().memory(|m| m.allows_interaction(layer))
}

/// Set while something outside egui lies over the whole page.
const PAGE_COVERED: &str = "starbase_page_covered";

/// Says whether something egui knows nothing of (a form in the web page) lies over everything; see [`is_covered`].
pub fn cover_page(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(PAGE_COVERED), on));
}

/// A search bar: a fully rounded field with [`text::SEARCH`] text.
pub fn search_field(ui: &mut Ui, look: &Look, id_salt: &str, value: &mut dyn egui::TextBuffer, hint: &str) -> Response {
    let id = ui.scope_id().with(("starbase_search", id_salt));
    framed_field(ui, look, egui::TextEdit::singleline(value), id, text::SEARCH, hint, radius::BUTTON)
}

/// [`search_field`] with a search icon at its start (the folder tree's "Find a folder").
pub fn search_field_icon(
    ui: &mut Ui,
    look: &Look,
    id_salt: &str,
    value: &mut dyn egui::TextBuffer,
    hint: &str,
    icon: Option<egui::Image<'static>>,
) -> Response {
    let id = ui.scope_id().with(("starbase_search", id_salt));
    framed_field_icon(ui, look, egui::TextEdit::singleline(value), id, text::BODY, hint, radius::BUTTON, icon, None, false)
}

/// [`search_field_icon`] filled (grey, no outline) like the search box in the Move dialog mockup.
pub fn search_field_icon_filled(
    ui: &mut Ui,
    look: &Look,
    id_salt: &str,
    value: &mut dyn egui::TextBuffer,
    hint: &str,
    icon: Option<egui::Image<'static>>,
) -> Response {
    let id = ui.scope_id().with(("starbase_search", id_salt));
    framed_field_icon(ui, look, egui::TextEdit::singleline(value), id, text::BODY, hint, radius::BUTTON, icon, None, true)
}

/// [`search_field_icon`] with one of the design crate's painted icons (e.g. [`view_bar::search_icon`]).
pub fn search_field_painted(
    ui: &mut Ui,
    look: &Look,
    id_salt: &str,
    value: &mut dyn egui::TextBuffer,
    hint: &str,
    paint: fn(&Ui, Rect, Color32),
) -> Response {
    let id = ui.scope_id().with(("starbase_search", id_salt));
    framed_field_icon(ui, look, egui::TextEdit::singleline(value), id, text::BODY, hint, radius::BUTTON, None, Some(paint), false)
}

/// A two-part (or more) switch: ONE outlined pill, the chosen part filled in the accent with
/// accent-outlined selection fill, the others card-coloured with accent text ("This folder | Include subfolders").
/// `widths` gives each part's least width. Returns each part's response (click = choose it).
/// Left / Right while a part has the keyboard focus moves to the part beside it. Returns the newly
/// chosen part (click or arrow key), if any, and each part's response. A `chosen` past the last part
/// means none (values that differ).
pub fn segmented(ui: &mut Ui, look: &Look, labels: &[&str], chosen: usize, widths: &[f32]) -> (Option<usize>, Vec<Response>) {
    segmented_dots(ui, look, labels, &[], chosen, widths)
}

/// Diameter of the dot [`segmented_dots`] draws before a part's word.
const SEGMENT_DOT: f32 = 8.0;

/// [`segmented`] with a small coloured dot before some parts' words (`dots[i]`, `None` = no dot):
/// the photo editor's curve channels ("● Red") and the change dot on "● Curve".
pub fn segmented_dots(
    ui: &mut Ui,
    look: &Look,
    labels: &[&str],
    dots: &[Option<Color32>],
    chosen: usize,
    widths: &[f32],
) -> (Option<usize>, Vec<Response>) {
    let font = ui_font(ui.style(), text::BODY);
    let dot = |i: usize| dots.get(i).copied().flatten();
    let extra = |i: usize| if dot(i).is_some() { SEGMENT_DOT + space::XS + 2.0 } else { 0.0 };
    let galleys: Vec<_> = labels.iter().map(|l| ui.painter().layout_no_wrap(l.to_string(), font.clone(), look.text)).collect();
    let ws: Vec<f32> =
        galleys.iter().enumerate().map(|(i, g)| (g.size().x + extra(i) + 2.0 * space::L).max(widths.get(i).copied().unwrap_or(0.0))).collect();
    let (rect, _) = ui.allocate_exact_size(vec2(ws.iter().sum(), size::BUTTON_HEIGHT), Sense::hover());
    let enabled = ui.is_enabled();
    let r = radius::BUTTON;
    let mut x = rect.left();
    let mut out = Vec::new();
    let mut lit = None;
    for i in 0..labels.len() {
        let part = egui::Rect::from_min_size(egui::pos2(x, rect.top()), vec2(ws[i], rect.height()));
        x += ws[i];
        let id = ui.scope_id().with(("starbase_segmented", rect.left() as i32, i, labels.join("|")));
        let resp = ui.interact(part, id, if enabled { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, i == chosen, labels[i]));
        let first = i == 0;
        let last = i + 1 == labels.len();
        let corner =
            CornerRadius { nw: if first { r } else { 0 }, sw: if first { r } else { 0 }, ne: if last { r } else { 0 }, se: if last { r } else { 0 } };
        let (fill, colour) = if i == chosen {
            (if enabled { look.selected } else { look.hover }, if enabled { look.text } else { look.dim })
        } else if resp.hovered() && enabled {
            (look.hover, look.accent)
        } else {
            (look.card, if enabled { look.accent } else { look.dim })
        };
        let painter = ui.painter();
        painter.rect_filled(part, corner, fill);
        if i == chosen {
            lit = Some((part, corner));
        } else if !last && i + 1 != chosen {
            painter.vline(part.right(), part.y_range(), Stroke::new(1.0, look.edge));
        }
        let g = painter.layout_no_wrap(labels[i].to_string(), font.clone(), colour);
        let left = part.center().x - (g.size().x + extra(i)) / 2.0;
        if let Some(c) = dot(i) {
            painter.circle_filled(egui::pos2(left + SEGMENT_DOT / 2.0, part.center().y), SEGMENT_DOT / 2.0, c);
        }
        painter.galley(egui::pos2(left + extra(i), part.center().y - g.size().y / 2.0), g, colour);
        out.push(resp);
    }
    ui.painter().rect_stroke(rect, CornerRadius::same(r), Stroke::new(1.0, look.edge), egui::StrokeKind::Inside);
    if let Some((part, corner)) = lit.filter(|_| enabled) {
        ui.painter().rect_stroke(part, corner, Stroke::new(1.0, look.accent), egui::StrokeKind::Inside);
    }
    // A clicked part takes the keyboard focus, so Left / Right work straight after.
    if let Some(r) = out.iter().find(|r| r.clicked()) {
        r.request_focus();
    }
    let mut picked = out.iter().position(|r| r.clicked()).filter(|&i| i != chosen);
    if enabled && out.iter().any(Response::has_focus) {
        let (left, right) = ui.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
        if chosen >= labels.len() {
            // None is chosen (values that differ): the keys go to the first or the last.
            picked = if left { Some(0) } else { labels.len().checked_sub(1).filter(|_| right) }.or(picked);
        } else if left && chosen > 0 {
            picked = Some(chosen - 1);
        } else if right && chosen + 1 < labels.len() {
            picked = Some(chosen + 1);
        }
        if let Some(i) = picked {
            out[i].request_focus();
        }
    }
    (picked, out)
}

/// The width of a [`share_pill`] showing `access` (to decide whether a row of buttons still fits).
pub fn share_pill_width(ui: &Ui, access: &str) -> f32 {
    share_pill_width_opt(ui, access, true)
}

/// [`share_pill_width`], with the Share half's word or (`word` false) its icon alone.
pub fn share_pill_width_opt(ui: &Ui, access: &str, word: bool) -> f32 {
    let (share, words) = share_pill_parts_opt(ui, access, word);
    share + words
}

/// The least width of each half of a [`share_pill`]: the Share half, then the access half.
fn share_pill_parts_opt(ui: &Ui, access: &str, word: bool) -> (f32, f32) {
    let font = ui_font(ui.style(), text::BODY);
    let w = |t: &str| ui.painter().layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE).size().x + ICON_SIZE + space::XS + 2.0 * space::L;
    (if word { w(SHARE_WORD) } else { ICON_SIZE + 2.0 * space::M }, w(access))
}

/// The word on a [`share_pill`]'s first half.
pub const SHARE_WORD: &str = "Share";

/// The two-part share pill (card 232), built like the [`segmented`] switch but both parts are
/// buttons: [share icon "Share" | access icon "Shared with 1"]. The Share half has the accent
/// text of a secondary button; the access half the filled look of a [`status_chip`]. When
/// `can_share` is false the Share half is greyed and neither half reacts (the caller shows why).
/// Returns the Share half's response, then the access half's: both open the share window.
pub fn share_pill(
    ui: &mut Ui,
    look: &Look,
    share_icon: Option<egui::Image<'_>>,
    access_icon: Option<egui::Image<'_>>,
    access: &str,
    can_share: bool,
) -> (Response, Response) {
    share_pill_opt(ui, look, share_icon, access_icon, access, can_share, true)
}

/// [`share_pill`]; with `word` false the Share half shows its icon alone (narrow rows, card 250:
/// the access words are a state and always stay).
pub fn share_pill_opt(
    ui: &mut Ui,
    look: &Look,
    share_icon: Option<egui::Image<'_>>,
    access_icon: Option<egui::Image<'_>>,
    access: &str,
    can_share: bool,
    word: bool,
) -> (Response, Response) {
    let (ws, wa) = share_pill_parts_opt(ui, access, word);
    let (rect, _) = ui.allocate_exact_size(vec2(ws + wa, size::BUTTON_HEIGHT), Sense::hover());
    let live = can_share && ui.is_enabled();
    let r = radius::BUTTON;
    let font = ui_font(ui.style(), text::BODY);
    let parts = [
        (
            egui::Rect::from_min_size(rect.min, vec2(ws, rect.height())),
            CornerRadius { nw: r, sw: r, ne: 0, se: 0 },
            if word { SHARE_WORD } else { "" },
            share_icon,
        ),
        (
            egui::Rect::from_min_size(rect.min + vec2(ws, 0.0), vec2(wa, rect.height())),
            CornerRadius { nw: 0, sw: 0, ne: r, se: r },
            access,
            access_icon,
        ),
    ];
    let mut out = Vec::new();
    // egui fades a disabled ui; paint the greyed look at full strength, as [`Pill`] does.
    let mut painter = ui.painter().clone();
    painter.set_opacity(1.0);
    for (i, (part, corner, word, icon)) in parts.into_iter().enumerate() {
        let id = ui.scope_id().with(("starbase_share_pill", rect.left() as i32, i));
        let resp = ui.interact(part, id, if live { Sense::click() } else { Sense::hover() });
        let enabled = live || i == 1;
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, if i == 0 { SHARE_WORD } else { word }));
        let hovered = live && resp.hovered();
        let (fill, colour) = match i {
            0 if !live => (look.card, look.dim),
            0 => (if hovered { look.hover } else { look.card }, look.accent),
            _ => (if hovered { look.selected } else { look.hover }, look.text),
        };
        painter.rect_filled(part, corner, fill);
        let g = painter.layout_no_wrap(word.to_string(), font.clone(), colour);
        let shift = if word.is_empty() { ICON_SIZE / 2.0 } else { (ICON_SIZE + space::XS) / 2.0 };
        let pos = part.center() - g.size() / 2.0 + vec2(shift, 0.0);
        if let Some(img) = icon {
            let at = egui::Rect::from_center_size(egui::pos2(pos.x - space::XS - ICON_SIZE / 2.0, part.center().y), vec2(ICON_SIZE, ICON_SIZE));
            img.tint(colour).paint_at(ui, at);
        }
        painter.galley(pos, g, colour);
        out.push(resp);
    }
    painter.vline(rect.left() + ws, rect.y_range(), Stroke::new(1.0, look.edge));
    painter.rect_stroke(rect, CornerRadius::same(r), Stroke::new(1.0, look.edge), egui::StrokeKind::Inside);
    let mut out = out.into_iter();
    match (out.next(), out.next()) {
        (Some(share_half), Some(access_half)) => (share_half, access_half),
        _ => unreachable!("the share pill always has two parts"),
    }
}
/// A colour that is data, not style (a photo pixel, a colour-range swatch): shown as given.
pub fn data_colour(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

/// The colour laid over the page behind a drawer or sheet (dims it).
pub fn scrim() -> Color32 {
    Color32::from_black_alpha(SCRIM_ALPHA)
}

/// How dark the [`scrim`] is (0-255).
pub const SCRIM_ALPHA: u8 = 140;

/// One row of a list (boards, albums, settings): the full width, [`LIST_ROW_HEIGHT`] tall, the
/// label at the left and an optional dim second text at the right; a soft fill under the pointer
/// and when `selected`. Click it like a button.
pub fn list_row(ui: &mut Ui, look: &Look, label: &str, detail: Option<&str>, selected: bool) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, LIST_ROW_HEIGHT), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        let fill = if selected {
            look.selected
        } else if response.hovered() {
            look.hover
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(rect, CornerRadius::same(radius::FIELD), fill);
        // A hairline divider under every row, inset like the text (hidden under a filled row).
        if fill == Color32::TRANSPARENT {
            let y = rect.bottom() - 0.5;
            painter.hline((rect.left() + space::L)..=(rect.right() - space::L), y, Stroke::new(1.0, look.edge.gamma_multiply(0.6)));
        }
        let font = ui_font(ui.style(), text::BODY);
        let left = rect.left_center() + vec2(space::L, 0.0);
        painter.text(left, egui::Align2::LEFT_CENTER, label, font, look.text);
        if let Some(detail) = detail {
            let right = rect.right_center() - vec2(space::L, 0.0);
            painter.text(right, egui::Align2::RIGHT_CENTER, detail, ui_font(ui.style(), text::NOTE), look.dim);
        }
    }
    response
}

/// Height of a [`side_row`] (card 170 side menu: folder rows and view rows).
pub const SIDE_ROW_H: f32 = 34.0;
/// Height of a [`side_row`] with a second line (the Storage row).
pub const SIDE_ROW_TALL: f32 = 44.0;

/// One row of the Drive/Photos side menu (card 170): `[▸/▾] [icon] Name… [note] [count]`, the
/// same row for folders and views. The name is cut first ("…"), then the note; the count never.
pub struct SideRow<'a> {
    /// Pixels from the row's left edge to the arrow slot (6 + 16 per level in the mockup).
    pub indent: f32,
    /// `Some(open)` draws the open/closed arrow; `None` leaves its 12 px slot empty.
    pub arrow: Option<bool>,
    pub icon: Option<egui::Image<'a>>,
    /// Draws the icon in this colour instead of the text colour (a coloured folder, card 251).
    pub icon_colour: Option<Color32>,
    /// A spinner in place of the icon (a retry in flight).
    pub busy: bool,
    pub name: &'a str,
    /// Grey words between the name and the count ("From Sam · Can view", "All accounts").
    pub note: Option<&'a str>,
    pub count: Option<&'a str>,
    /// A second, small line under the name (the Storage row's "412 GB used of 2 TB").
    pub sub: Option<&'a str>,
    pub selected: bool,
    /// Can't be reached: grey name, the note in the warning colour and never cut.
    pub bad: bool,
}

/// What [`side_row`] drew.
pub struct SideRowOut {
    pub response: Response,
    /// The arrow's click area, when there is an arrow.
    pub arrow: Option<egui::Rect>,
    /// The name was cut with "…" (the full name is the hover text).
    pub cut: bool,
    /// The note was cut too (the name had nothing left to give).
    pub note_cut: bool,
}

/// Draws one [`SideRow`], the full width. Click it like a button.
pub fn side_row(ui: &mut Ui, look: &Look, row: SideRow<'_>) -> SideRowOut {
    let h = if row.sub.is_some() { SIDE_ROW_TALL } else { SIDE_ROW_H };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), row.selected, row.name));
    let fill = match (row.selected, row.bad) {
        (true, true) => look.hover,
        (true, false) => look.selected,
        _ if response.hovered() => look.hover,
        _ => Color32::TRANSPARENT,
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same((SIDE_ROW_H / 2.0) as u8), fill);
    let cy = rect.center().y;
    let x = rect.left() + row.indent;
    // Arrow slot: 12 px, a small filled triangle (no font glyph needed).
    let arrow = row.arrow.map(|open| {
        let c = egui::pos2(x + 6.0, cy);
        let pts = if open {
            vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)]
        } else {
            vec![c + vec2(-2.0, -4.0), c + vec2(3.0, 0.0), c + vec2(-2.0, 4.0)]
        };
        painter.add(egui::Shape::convex_polygon(pts, look.dim, Stroke::NONE));
        egui::Rect::from_center_size(c, vec2(20.0, 20.0))
    });
    let icon_r = egui::Rect::from_min_size(egui::pos2(x + 20.0, cy - 9.0), vec2(18.0, 18.0));
    if row.busy {
        egui::Spinner::new().size(16.0).color(look.dim).paint_at(ui, icon_r);
    } else if let Some(img) = row.icon {
        img.tint(match (row.bad, row.icon_colour) {
            (true, _) => look.dim,
            (false, Some(c)) => c,
            _ => look.text,
        })
        .paint_at(ui, icon_r);
    }
    let text_x = x + 46.0;
    let right = rect.right() - 10.0;
    let small = ui_font(ui.style(), text::NOTE);
    let mut end = right;
    if let Some(c) = row.count {
        let g = painter.layout_no_wrap(c.to_owned(), small.clone(), look.dim);
        end -= g.size().x;
        painter.galley(egui::pos2(end, cy - g.size().y / 2.0), g, look.dim);
        end -= 4.0;
    }
    let name_colour = if row.bad { look.dim } else { look.text };
    let name_y = if row.sub.is_some() { cy - 8.0 } else { cy };
    // The name keeps at least this much before the note gives way.
    let keep_name = 48.0;
    let mut note_cut = false;
    if let Some(n) = row.note {
        let colour = if row.bad { look.danger } else { look.dim };
        let full = painter.layout_no_wrap(n.to_owned(), small.clone(), colour).size().x;
        let room = (end - text_x).max(0.0);
        let max = if row.bad { room } else { (room * 0.6).min((room - keep_name).max(0.0)) };
        let (g, cut) = one_line(&painter, n, small.clone(), colour, max.min(full));
        note_cut = cut;
        end -= g.size().x;
        painter.galley(egui::pos2(end, name_y - g.size().y / 2.0), g, colour);
        end -= 8.0;
    }
    let (g, cut) = one_line(&painter, row.name, ui_font(ui.style(), text::BODY), name_colour, end - text_x);
    painter.galley(egui::pos2(text_x, name_y - g.size().y / 2.0), g, name_colour);
    if let Some(sub) = row.sub {
        let (g, _) = one_line(&painter, sub, small, look.dim, right - text_x);
        painter.galley(egui::pos2(text_x, cy + 8.0 - g.size().y / 2.0), g, look.dim);
    }
    let response = if cut { response.on_hover_text(row.name) } else { response };
    SideRowOut { response, arrow, cut, note_cut }
}

/// The side menu's line between the folders and the views: 1 px, 12 px above, 10 px below,
/// inset 6 px (card 170 mockup).
pub fn side_line(ui: &mut Ui, look: &Look) {
    ui.add_space(12.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline((r.left() + 6.0)..=(r.right() - 6.0), r.center().y, Stroke::new(1.0, look.edge));
    ui.add_space(10.0);
}

/// A two-part icon switch (card 125: Notes' list / grid, mockup `[≡|▦]`): two 40 × 32 halves
/// with round outer ends, an outline, and the chosen half filled with [`Look::selected`].
/// Returns the half clicked, and both halves' responses (for test targets).
pub fn icon_pair(ui: &mut Ui, look: &Look, icons: [Option<egui::Image<'_>>; 2], tips: [&str; 2], chosen: usize) -> (Option<usize>, [Response; 2]) {
    let (rect, _) = ui.allocate_exact_size(vec2(80.0, 32.0), Sense::hover());
    let mut clicked = None;
    let mut out = Vec::with_capacity(2);
    for (i, icon) in icons.into_iter().enumerate() {
        let half = egui::Rect::from_min_size(rect.min + vec2(40.0 * i as f32, 0.0), vec2(40.0, 32.0));
        let r = ui.interact(half, ui.scope_id().with(("icon_pair", tips[i])), Sense::click());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), i == chosen, tips[i]));
        let corners = if i == 0 { CornerRadius { nw: 16, sw: 16, ne: 0, se: 0 } } else { CornerRadius { nw: 0, sw: 0, ne: 16, se: 16 } };
        let fill = if i == chosen {
            look.selected
        } else if r.hovered() {
            look.hover
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(half, corners, fill);
        if let Some(img) = icon {
            img.tint(look.text).paint_at(ui, egui::Rect::from_center_size(half.center(), vec2(20.0, 20.0)));
        }
        if r.clicked() {
            clicked = Some(i);
        }
        out.push(r.on_hover_text(tips[i]));
    }
    ui.painter().rect_stroke(rect, CornerRadius::same(16), Stroke::new(1.0, look.edge), egui::StrokeKind::Inside);
    ui.painter().vline(rect.center().x, rect.y_range(), Stroke::new(1.0, look.edge));
    let second = out.pop().expect("two halves");
    let first = out.pop().expect("two halves");
    (clicked, [first, second])
}

/// Height of a [`side_heading`] row.
pub const SIDE_HEAD_H: f32 = 28.0;

/// A group heading in a side menu (card 125: Notes' "Notebooks" and "Labels"): 13 px dim
/// semibold words at the rows' text inset, and, when `add` is given, a round 24 px "+" button at
/// the right end of the row (returned, so the app can hang its action on it).
pub fn side_heading(ui: &mut Ui, look: &Look, word: &str, add: Option<egui::Image<'_>>) -> Option<Response> {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), SIDE_HEAD_H), Sense::hover());
    let font = ui_font(ui.style(), text::NOTE);
    let g = ui.painter().layout_no_wrap(word.to_string(), font, look.dim);
    ui.painter().galley(egui::pos2(rect.left() + 18.0, rect.center().y - g.size().y / 2.0), g, look.dim);
    let img = add?;
    let r = egui::Rect::from_center_size(egui::pos2(rect.right() - 22.0, rect.center().y), vec2(SIDE_HEAD_H, SIDE_HEAD_H));
    let response = ui.interact(r, ui.scope_id().with(("side_heading_add", word)), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), format!("New {word}")));
    if response.hovered() {
        ui.painter().circle_filled(r.center(), SIDE_HEAD_H / 2.0, look.hover);
    }
    img.tint(look.text).paint_at(ui, egui::Rect::from_center_size(r.center(), vec2(20.0, 20.0)));
    Some(response)
}

/// The outline round a side-menu row that is open but not the highlighted view (card 125: the
/// open notebook, while "Notes" stays filled).
pub fn side_outline(ui: &Ui, look: &Look, rect: egui::Rect) {
    ui.painter().rect_stroke(rect, CornerRadius::same((SIDE_ROW_H / 2.0) as u8), Stroke::new(1.0, look.dim), egui::StrokeKind::Inside);
}

/// Height of [`side_top_button`] (card 170 mockup `.btn`).
pub const SIDE_TOP_H: f32 = 44.0;

/// Size of the icon on [`side_top_button`].
pub const SIDE_TOP_ICON: f32 = 18.0;

/// The button at the top of a side menu (card 170 mockup `.btn`): Drive's "New", Photos'
/// "Upload". Only as wide as its icon and word, [`SIDE_TOP_H`] high, corner 16, 20 px either side,
/// filled with [`Look::selected`] and the normal text colour, 14 px; 2 px in from the left and
/// top with 10 px under it. Disabled (a folder you can only view): drawn at 45 %. Hang a menu on
/// the returned response.
pub fn side_top_button(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'_>>, word: &str) -> Response {
    ui.add_space(2.0);
    let enabled = ui.is_enabled();
    let font = ui_font(ui.style(), text::BODY);
    let galley = ui.painter().layout_no_wrap(word.to_string(), font, look.text);
    let icon_w = if icon.is_some() { SIDE_TOP_ICON + space::S } else { 0.0 };
    let width = 20.0 + icon_w + galley.size().x + 20.0;
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), SIDE_TOP_H), Sense::hover());
    let rect = egui::Rect::from_min_size(row.min + vec2(2.0, 0.0), vec2(width, SIDE_TOP_H));
    let response = ui.interact(rect, ui.scope_id().with(("side_top", word)), if enabled { Sense::click() } else { Sense::hover() });
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, word));
    if ui.is_rect_visible(rect) {
        let fill = if response.is_pointer_button_down_on() {
            look.selected.gamma_multiply(0.85)
        } else if response.hovered() && enabled {
            look.selected.gamma_multiply(0.92)
        } else {
            look.selected
        };
        let alpha = if enabled { 1.0 } else { 0.45 };
        let ink = look.text.gamma_multiply(alpha);
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(16), fill.gamma_multiply(alpha));
        let mut x = rect.left() + 20.0;
        if let Some(icon) = icon {
            let at = egui::Rect::from_min_size(egui::pos2(x, rect.center().y - SIDE_TOP_ICON / 2.0), vec2(SIDE_TOP_ICON, SIDE_TOP_ICON));
            icon.tint(ink).paint_at(ui, at);
            x += icon_w;
        }
        ui.painter().galley_with_override_text_color(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, ink);
    }
    ui.add_space(10.0);
    response
}

/// The empty state of a page: centred, [`space::XL`] from the top, a bold title, one dim hint
/// line and, when `button` is given, one main button. Returns that button's response, if any.
pub fn empty_state(ui: &mut Ui, look: &Look, title: &str, hint: &str, button: Option<&str>) -> Option<Response> {
    empty_state_with_icon(ui, look, None, title, hint, button)
}

/// [`empty_state`] with a 48 px icon above the title (tint it with [`Look::dim`]).
pub fn empty_state_with_icon(
    ui: &mut Ui,
    look: &Look,
    icon: Option<egui::Image<'_>>,
    title: &str,
    hint: &str,
    button: Option<&str>,
) -> Option<Response> {
    let mut clicked = None;
    ui.add_space(space::XL);
    ui.vertical_centered(|ui| {
        if let Some(img) = icon {
            ui.add(img.fit_to_exact_size(vec2(48.0, 48.0)));
            ui.add_space(space::M);
        }
        if !title.is_empty() {
            ui.label(RichText::new(title).size(text::BODY).strong().color(look.text));
        }
        if !hint.is_empty() {
            ui.add_space(space::XS);
            ui.label(RichText::new(hint).size(text::NOTE).color(look.dim));
        }
        if let Some(b) = button {
            ui.add_space(space::L);
            clicked = Some(ui.add(primary_button(look, b)));
        }
    });
    clicked
}

/// What an [`empty_page`] drew: its buttons' responses (each `None` when not asked for).
pub struct EmptyPage {
    pub main: Option<Response>,
    pub second: Option<Response>,
}

/// The one empty page for every app (card 127): a centred dim 48 px icon, a 16 px heading, one
/// 14 px line, then up to two buttons side by side: the main one (`button`, filled) and a
/// secondary one (`second`, outlined), e.g. "Turn on" and "Show as files". A page whose way
/// forward is elsewhere passes only `second`. Starts [`space::XL`] from the top.
pub fn empty_page(
    ui: &mut Ui,
    look: &Look,
    icon: Option<egui::Image<'_>>,
    heading: &str,
    line: &str,
    button: Option<&str>,
    second: Option<&str>,
) -> EmptyPage {
    let buttons: Vec<(&str, bool)> = [(button, true), (second, false)].into_iter().filter_map(|(l, main)| l.map(|l| (l, main))).collect();
    let mut made = status_page(ui, look, icon, heading, line, &buttons).into_iter();
    let main = button.and_then(|_| made.next());
    let second = second.and_then(|_| made.next());
    EmptyPage { main, second }
}

/// The page body under [`empty_page`], [`pages::error_page`] and [`pages::binned_page`]: a
/// centred dim 48 px icon, a 16 px heading, one 14 px line, then `buttons` side by side, each
/// `(label, filled)`: filled = the main look, else outlined. Returns one response per button.
/// Starts [`space::XL`] from the top.
pub fn status_page(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'_>>, heading: &str, line: &str, buttons: &[(&str, bool)]) -> Vec<Response> {
    let draw = icon.map(|img| move |ui: &mut Ui| drop(ui.add(img.fit_to_exact_size(vec2(48.0, 48.0)))));
    status_body(ui, look, draw, heading, line, buttons)
}

/// [`empty_page`] with the round grey face (a head and shoulders, [`face_placeholder`]) as its
/// 48 px icon: People's "no people yet", "face recognition is off" and similar pages.
pub fn empty_page_face(ui: &mut Ui, look: &Look, heading: &str, line: &str, button: Option<&str>, second: Option<&str>) -> EmptyPage {
    let buttons: Vec<(&str, bool)> = [(button, true), (second, false)].into_iter().filter_map(|(l, main)| l.map(|l| (l, main))).collect();
    let draw = |ui: &mut Ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(48.0, 48.0), egui::Sense::hover());
        face_placeholder(ui.painter(), rect.center(), 24.0, look);
    };
    let mut made = status_body(ui, look, Some(draw), heading, line, &buttons).into_iter();
    let main = button.and_then(|_| made.next());
    let second = second.and_then(|_| made.next());
    EmptyPage { main, second }
}

/// A person with no picture: a grey circle of `radius` around `centre` holding a lighter head
/// and shoulders, cut to the circle (drawn as shapes, so no font glyph is needed).
pub fn face_placeholder(painter: &egui::Painter, centre: egui::Pos2, radius: f32, look: &Look) {
    let figure = look.dim.gamma_multiply(0.75);
    painter.circle_filled(centre, radius, look.hover);
    // In a 40-unit box with the circle at (20, 20) r 20: head at (20, 16) r 7.5, shoulders a
    // dome from (5, 44) up to (20, 27) and down to (35, 44), as in the mockup's drawing.
    let k = radius / 20.0;
    let at = |x: f32, y: f32| egui::pos2(centre.x + (x - 20.0) * k, centre.y + (y - 20.0) * k);
    painter.circle_filled(at(20.0, 16.0), 7.5 * k, figure);
    let bez = |a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2], t: f32| {
        let u = 1.0 - t;
        let f = |i: usize| u * u * u * a[i] + 3.0 * u * u * t * b[i] + 3.0 * u * t * t * c[i] + t * t * t * d[i];
        [f(0), f(1)]
    };
    let mut dome: Vec<[f32; 2]> = (0..=16).map(|i| bez([5.0, 44.0], [6.0, 33.0], [12.0, 27.0], [20.0, 27.0], i as f32 / 16.0)).collect();
    dome.extend((1..=16).map(|i| bez([20.0, 27.0], [28.0, 27.0], [34.0, 33.0], [35.0, 44.0], i as f32 / 16.0)));
    let inside = |p: &[f32; 2]| (p[0] - 20.0).hypot(p[1] - 20.0) < 19.8;
    let mut pts: Vec<[f32; 2]> = dome.into_iter().filter(inside).collect();
    let (Some(first), Some(last)) = (pts.first().copied(), pts.last().copied()) else { return };
    // Close it along the bottom of the circle, from the right edge round to the left.
    let ang = |p: [f32; 2]| (p[1] - 20.0).atan2(p[0] - 20.0);
    let (a0, mut a1) = (ang(last), ang(first));
    if a1 < a0 {
        a1 += std::f32::consts::TAU;
    }
    pts.extend((1..24).map(|i| {
        let a = a0 + (a1 - a0) * i as f32 / 24.0;
        [20.0 + 19.8 * a.cos(), 20.0 + 19.8 * a.sin()]
    }));
    painter.add(egui::Shape::convex_polygon(pts.into_iter().map(|p| at(p[0], p[1])).collect(), figure, egui::Stroke::NONE));
}

/// The body of [`status_page`] with any icon drawer (48 px tall) above the heading.
fn status_body(ui: &mut Ui, look: &Look, icon: Option<impl FnOnce(&mut Ui)>, heading: &str, line: &str, buttons: &[(&str, bool)]) -> Vec<Response> {
    let mut out = Vec::new();
    ui.add_space(space::XL);
    ui.vertical_centered(|ui| {
        if let Some(draw) = icon {
            draw(ui);
            ui.add_space(space::M);
        }
        if !heading.is_empty() {
            ui.label(RichText::new(heading).size(text::HEADING).strong().color(look.text));
        }
        if !line.is_empty() {
            ui.add_space(space::XS);
            dim_sentence(ui, look, line);
        }
        if buttons.is_empty() {
            return;
        }
        ui.add_space(space::L);
        // Measure the row first so the buttons sit centred, in the order given.
        let pills: Vec<Pill> = buttons.iter().map(|(l, main)| if *main { primary_button(look, l) } else { secondary_button(look, l) }).collect();
        let widths: Vec<f32> = pills.iter().map(|p| pill_width(ui, p)).collect();
        let total = widths.iter().sum::<f32>() + space::S * (widths.len() as f32 - 1.0);
        let left = ui.max_rect().center().x - total / 2.0;
        let top = ui.cursor().top();
        let mut x = left;
        for (pill, w) in pills.into_iter().zip(widths) {
            let rect = egui::Rect::from_min_size(egui::pos2(x, top), vec2(w, size::BUTTON_HEIGHT));
            out.push(ui.put(rect, pill));
            x += w + space::S;
        }
    });
    out
}

/// How wide a [`Pill`] lays out: its text plus padding, at least [`BUTTON_MIN_WIDTH`].
fn pill_width(ui: &Ui, p: &Pill) -> f32 {
    let w = ui.painter().layout_no_wrap(p.label.clone(), ui_font(ui.style(), text::BODY), Color32::WHITE).size().x;
    (w + 2.0 * space::L).max(BUTTON_MIN_WIDTH).max(p.min.map_or(0.0, |m| m.x))
}

/// A quiet button: no frame until hovered, [`size::ROW_HEIGHT`] high, round; an optional icon
/// before the text (`label` empty = icon only); lit with [`Look::selected`] when `on`. Toolbar
/// actions, the selection bar, sorting: everything that is neither the main action nor a menu row.
pub fn quiet_button(look: &Look, icon: Option<egui::Image<'static>>, label: &str, on: bool) -> egui::Button<'static> {
    let t = RichText::new(label.to_string()).size(text::BODY).color(look.text);
    let b = match icon.map(|i| i.fit_to_exact_size(vec2(ICON_SIZE, ICON_SIZE))) {
        Some(img) if label.is_empty() => egui::Button::image(img),
        Some(img) => egui::Button::image_and_text(img, t),
        None => egui::Button::new(t),
    };
    let b = b.frame_when_inactive(on).corner_radius(CornerRadius::same(radius::BUTTON)).min_size(vec2(size::ROW_HEIGHT, size::ROW_HEIGHT));
    if on { b.fill(look.selected) } else { b }
}

// ---------------------------------------------------------------- shared text and tick box (card 294)

/// The proportional font at `size` for a shared widget: the design crate's own face inside a window
/// that asked for it with [`shared_style`], the app's proportional font everywhere else.
pub fn ui_font(style: &egui::Style, size: f32) -> egui::FontId {
    match &style.override_font_id {
        Some(f) => egui::FontId::new(size, f.family.clone()),
        None => egui::FontId::proportional(size),
    }
}

/// Makes `ui` draw the same in every app (card 294): every text in the design crate's face
/// ([`crate::header::FAMILY`], Roboto) at egui's standard text sizes, and egui's standard spacing
/// (icon and control sizes), whatever font and style the app installed (Docs and Slides install
/// Inter as their proportional font). The Share window looked different in Docs than in Drive and
/// Photos because it inherited these. Colours still come from the app's theme.
pub fn shared_style(ui: &mut Ui) {
    let f = crate::header::font(ui.ctx(), text::BODY);
    let st = ui.style_mut();
    st.text_styles = egui::Style::default().text_styles;
    for id in st.text_styles.values_mut() {
        if id.family == egui::FontFamily::Proportional {
            id.family = f.family.clone();
        }
    }
    st.override_font_id = Some(f);
    st.spacing = egui::style::Spacing::default();
}

/// The side of [`tick_box`]'s square.
pub const TICK_SIZE: f32 = 16.0;

/// The one tick box of the shared windows (card 294): a rounded square outlined in [`Look::edge`],
/// filled with [`Look::accent`] and an [`Look::on_accent`] tick when on, the label after it. Painted
/// here from the Look, never by `egui::Checkbox`, so no app's own egui style changes it. An empty
/// `label` gives the square alone (name it with `widget_info` afterwards).
pub fn tick_box(ui: &mut Ui, look: &Look, on: &mut bool, label: impl Into<egui::WidgetText>) -> Response {
    let label: egui::WidgetText = label.into();
    let galley = (!label.is_empty()).then(|| label.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body));
    let gap = if galley.is_some() { space::S } else { 0.0 };
    let w = TICK_SIZE + gap + galley.as_ref().map_or(0.0, |g| g.size().x);
    let h = TICK_SIZE.max(galley.as_ref().map_or(0.0, |g| g.size().y));
    let (rect, mut r) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let (enabled, checked) = (ui.is_enabled(), *on);
    let words = galley.as_ref().map_or(String::new(), |g| g.text().to_string());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, checked, &words));
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let square = Rect::from_min_size(egui::pos2(rect.min.x, rect.center().y - TICK_SIZE / 2.0), vec2(TICK_SIZE, TICK_SIZE));
        let fade = |c: Color32| if enabled { c } else { c.gamma_multiply(0.5) };
        let corner = CornerRadius::same(3);
        if checked {
            p.rect_filled(square, corner, fade(look.accent));
            let s = Stroke::new(2.0, fade(look.on_accent));
            let (a, b, c) = (square.lerp_inside(vec2(0.22, 0.52)), square.lerp_inside(vec2(0.42, 0.72)), square.lerp_inside(vec2(0.78, 0.30)));
            p.line_segment([a, b], s);
            p.line_segment([b, c], s);
        } else {
            let edge = if r.hovered() && enabled { look.accent } else { look.dim };
            p.rect_stroke(square, corner, Stroke::new(1.5, fade(edge)), egui::StrokeKind::Inside);
        }
        if let Some(g) = galley {
            let at = egui::pos2(square.max.x + gap, rect.center().y - g.size().y / 2.0);
            p.galley(at, g, fade(look.text));
        }
    }
    r
}

// ---------------------------------------------------------------- menus (guide section 8)

/// Sets a menu's `Ui` up the guide's way: flat full-width rows [`MENU_INSET`] from the sides,
/// [`MENU_ROW_HEIGHT`] tall, [`Look::hover`] under the pointer, no corners on the rows. Call first
/// thing inside the menu's closure; `width` is the menu's width (220 plain, 320 with shortcuts or
/// icons).
pub fn menu_style(ui: &mut Ui, look: &Look, width: f32) {
    ui.set_min_width(width);
    ui.set_max_width(width);
    let st = ui.style_mut();
    st.spacing.button_padding = vec2(MENU_INSET, 7.0);
    st.spacing.item_spacing = vec2(14.0, 0.0);
    st.spacing.icon_width = 10.0;
    let w = &mut st.visuals.widgets;
    for (state, fill) in
        [(&mut w.inactive, Color32::TRANSPARENT), (&mut w.hovered, look.hover), (&mut w.active, look.hover), (&mut w.open, look.hover)]
    {
        state.bg_stroke = Stroke::NONE;
        state.weak_bg_fill = fill;
        state.corner_radius = CornerRadius::ZERO;
        state.expansion = 0.0;
    }
}

fn row(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'_>>, label: &str, keys: &str, enabled: bool, colour: Color32) -> Response {
    let text = RichText::new(label).size(text::BODY).color(colour);
    let has_icon = icon.is_some();
    let b = match icon {
        Some(img) => egui::Button::image_and_text(img.fit_to_exact_size(vec2(ICON_SIZE, ICON_SIZE)), text),
        None => egui::Button::new(text),
    };
    // A menu row is always one line: a long label (a 150-character folder name) is cut with "..."
    // and the whole name shows on hover.
    let b = b.wrap_mode(egui::TextWrapMode::Truncate);
    let room = ui.available_width() - 2.0 * MENU_INSET - if has_icon { ICON_SIZE + 14.0 } else { 0.0 };
    let full = ui.painter().layout_no_wrap(label.to_owned(), ui_font(ui.style(), text::BODY), colour).size().x;
    // The shortcut column: grey, at the right edge of the row.
    let b = if keys.is_empty() { b } else { b.shortcut_text(RichText::new(keys).size(text::NOTE).color(look.dim)) };
    let r = ui.add_enabled(enabled, b.min_size(vec2(ui.available_width(), MENU_ROW_HEIGHT)));
    if full > room { r.on_hover_text(label) } else { r }
}

/// One menu row: an optional icon, the label, and its keyboard shortcut grey at the right. A row
/// that can't be used now is greyed out (`enabled` false) rather than hidden.
pub fn menu_row(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'_>>, label: &str, keys: &str, enabled: bool) -> Response {
    row(ui, look, icon, label, keys, enabled, look.text)
}

/// The destructive menu row ("Move to bin"): red text, the last row of its menu after a divider.
pub fn menu_row_danger(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'_>>, label: &str, keys: &str, enabled: bool) -> Response {
    row(ui, look, icon, label, keys, enabled, look.danger)
}

/// Grey of a menu row's shortcut and submenu arrow.
pub const MENU_KEYS: Color32 = Color32::from_rgb(0x80, 0x86, 0x8B);

/// Gives the menu drawn in `ui` the design crate's own face (Roboto), whatever font the app installed. A
/// sub-menu is a window of its own and needs it again. Rows then take their words from [`menu_words`].
pub fn menu_face(ui: &mut Ui) {
    let face = crate::header::font(ui.ctx(), text::BODY);
    ui.style_mut().override_font_id = Some(face);
}

/// `words` at `size` in the face of this `ui`; a sign that face hasn't got (an arrow, a bullet, a name in
/// Chinese) comes in the app's own font.
pub fn menu_words(ui: &Ui, words: &str, size: f32, colour: Color32) -> egui::WidgetText {
    let face = ui_font(ui.style(), size);
    let plain = egui::FontId::proportional(size);
    let runs = ui.ctx().fonts_mut(|f| {
        let mut runs: Vec<(bool, String)> = Vec::new();
        for c in words.chars() {
            let has = f.has_glyph(&face, c);
            match runs.last_mut() {
                Some((same, run)) if *same == has => run.push(c),
                _ => runs.push((has, c.to_string())),
            }
        }
        runs
    });
    if runs.iter().all(|(has, _)| *has) {
        return RichText::new(words).size(size).color(colour).into();
    }
    let mut job = egui::text::LayoutJob::default();
    for (has, run) in runs {
        let font_id = if has { face.clone() } else { plain.clone() };
        job.append(&run, 0.0, egui::TextFormat { font_id, color: colour, valign: ui.text_valign(), ..Default::default() });
    }
    job.into()
}

/// How wide [`menu_words`] are.
pub fn menu_words_width(ui: &Ui, words: &str, size: f32) -> f32 {
    menu_words(ui, words, size, Color32::WHITE).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button).size().x
}

/// Text of a menu row: a plain text gets the row's size and `colour`, [`menu_words`] keep their own.
fn row_words(words: impl Into<egui::WidgetText>, size: f32, colour: Color32) -> egui::WidgetText {
    match words.into() {
        egui::WidgetText::Text(t) => RichText::new(t).size(size).color(colour).into(),
        own => own,
    }
}

/// The size of the keys in a menu row.
pub const MENU_KEYS_SIZE: f32 = 13.0;

/// One menu row as a button, for menus drawn through a fork's host hook (GridCraft's and
/// WordCraft's `MenuLook`) and the Sheets and Slides menus: `icon` (pass a transparent icon to keep
/// the label in line with iconed neighbours), the label in `colour`, and the shortcut grey at the
/// right. 32 px tall; [`menu_style`] makes it fill the menu's width. The (maybe empty) shortcut's
/// stretch keeps the label at the left.
pub fn menu_row_button(
    icon: Option<egui::Image<'static>>,
    label: impl Into<egui::WidgetText>,
    keys: impl Into<egui::WidgetText>,
    colour: Color32,
) -> egui::Button<'static> {
    let words = row_words(label, text::BODY, colour);
    let b = match icon {
        Some(img) => egui::Button::image_and_text(img, words),
        None => egui::Button::new(words),
    };
    let b = b.shortcut_text(row_words(keys, MENU_KEYS_SIZE, MENU_KEYS));
    b.frame_when_inactive(false).min_size(vec2(0.0, MENU_ROW_HEIGHT))
}

/// A menu row that opens a submenu: [`menu_row_button`] `width` wide with `arrow` (the icon set's
/// `arrow_right`, a picture so the row is still named by its wording; egui's arrow without one)
/// at the right edge.
pub fn menu_sub_button(
    icon: Option<egui::Image<'static>>,
    label: impl Into<egui::WidgetText>,
    arrow: Option<egui::Image<'static>>,
    colour: Color32,
    width: f32,
) -> egui::Button<'static> {
    let b = menu_row_button(icon, label, "", colour).min_size(vec2(width, MENU_ROW_HEIGHT));
    match arrow {
        Some(arrow) => b.right_text(arrow),
        None => b.right_text(egui::containers::menu::SubMenuButton::arrow_atom(Some(MENU_KEYS))),
    }
}

/// A menu divider: a light `line` with 8 px above and below, `width` wide.
pub fn menu_divider(ui: &mut Ui, line: Color32, width: f32) {
    ui.add_space(8.0);
    let (r, _) = ui.allocate_exact_size(vec2(width, 1.0), egui::Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, line));
    ui.add_space(8.0);
}

/// The menu divider's colour, light or dark.
pub fn menu_line(dark: bool) -> Color32 {
    if dark { rgb(crate::current::sheets::dark::DIVIDER) } else { rgb(crate::current::sheets::DIVIDER) }
}

/// How long a greyed control's reason note stays after a click or tap, in seconds.
pub const TAP_SECS: f64 = 3.0;

/// Keeps the menu (or other popup) that `ui` is drawn in open after this frame's click. egui
/// closes a menu on any click inside it, which hid the reason note of a greyed row the moment it
/// was tapped (touch screens have no hover). Does nothing outside a popup.
pub fn keep_menu_open(ui: &Ui) {
    if egui::containers::menu::is_in_menu(ui) {
        // egui's Popup closes only when the click's press started while it was open; it keeps that
        // flag under `<popup id>.with("press_started_while_open")`, and the popup's id is its layer's.
        let key = ui.layer_id().id.with("press_started_while_open");
        ui.ctx().data_mut(|d| d.insert_temp(key, false));
    }
}

/// The reason a greyed control can't be used (`text`), shown under it on hover and for
/// [`TAP_SECS`] after a click or tap. A click inside a menu keeps the menu open
/// ([`keep_menu_open`]). `r` must sense clicks (e.g. `ui.interact(rect, id, Sense::click())`).
/// Returns whether the note is showing.
pub fn reason_note(ui: &Ui, r: &Response, id: egui::Id, text: &str) -> bool {
    let ctx = ui.ctx();
    let now = ctx.input(|i| i.time);
    let key = id.with("reason_note_tap");
    if r.clicked() {
        ctx.data_mut(|d| d.insert_temp(key, now));
        keep_menu_open(ui);
    }
    let tapped = ctx.data(|d| d.get_temp::<f64>(key)).is_some_and(|t| now - t < TAP_SECS);
    if tapped {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
    let on = tapped || r.hovered();
    if on {
        egui::Area::new(id.with("reason_note"))
            .order(egui::Order::Tooltip)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(egui::pos2(r.rect.max.x, r.rect.max.y + 6.0))
            .interactable(false)
            .show(ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(text);
                });
            });
    }
    on
}

/// A [`menu_row`] that, when greyed, explains why: `reason` shows on hover and after a click or
/// tap, and the click keeps the menu open ([`reason_note`]).
pub fn menu_row_reason(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'_>>, label: &str, keys: &str, enabled: bool, reason: &str) -> Response {
    let r = menu_row(ui, look, icon, label, keys, enabled);
    if !enabled {
        let id = ui.scope_id().with(("menu_row_reason", label));
        let hit = ui.interact(r.rect, id, Sense::click());
        reason_note(ui, &hit, id, reason);
    }
    r
}

/// A small status chip, as under a folder's title (card tree, mockup A): an icon and a word in a
/// filled pill with a thin edge: "Only you", "Shared with 3", "Can view", "Empty".
pub fn status_chip(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'_>>, label: &str) -> Response {
    Frame::NONE
        .fill(look.hover)
        .stroke(Stroke::new(1.0, look.edge))
        .corner_radius(radius::BUTTON)
        .inner_margin(Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            if let Some(img) = icon {
                ui.add(img.fit_to_exact_size(vec2(14.0, 14.0)));
            }
            ui.label(RichText::new(label).size(text::CHIP).color(look.text));
        })
        .response
}

/// A full-width notice strip (card 170, the view-only folder's note): a filled band in the hover
/// colour with an icon and one line of text, e.g. "You can view this folder. To add or change
/// files, ask Sam, who owns it."
pub fn notice_strip(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'_>>, words: &str) -> Response {
    strip(ui, look, icon, words, None).0
}

/// [`notice_strip`] with a button after the words: its place, and whether it was clicked.
pub fn notice_strip_button(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'_>>, words: &str, button: &str) -> (Rect, bool) {
    strip(ui, look, icon, words, Some(button)).1.map_or((Rect::NOTHING, false), |b| (b.rect, b.clicked()))
}

fn strip(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'_>>, words: &str, button: Option<&str>) -> (Response, Option<Response>) {
    let mut pressed = None;
    let r = Frame::NONE
        .fill(look.hover)
        .corner_radius(radius::BUTTON)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                if button.is_some() {
                    // The words stand in the middle of the button's height.
                    ui.set_min_height(size::BUTTON_HEIGHT);
                }
                if let Some(img) = icon {
                    ui.add(img.fit_to_exact_size(vec2(16.0, 16.0)));
                }
                let button = button.map(|b| secondary_button(look, b));
                // On a narrow page the words wrap beside the button instead of pushing it off.
                let room = ui.available_width() - button.as_ref().map_or(0.0, |b| b.width(ui) + 3.0 * space::S);
                ui.scope(|ui| {
                    ui.set_max_width(room.max(0.0));
                    ui.add(copyable(RichText::new(words).size(text::CHIP).color(look.text)).wrap());
                });
                if let Some(b) = button {
                    ui.add_space(space::S);
                    pressed = Some(ui.add(b));
                }
            });
        })
        .response;
    (r, pressed)
}

#[cfg(test)]
mod reason_tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn a_strips_words_stand_in_the_middle_of_its_button() {
        let mut h = Harness::builder().with_size(vec2(600.0, 90.0)).build_ui(|ui| {
            notice_strip_button(ui, &Look::LIGHT, None, "This is a template.", "New document from it");
        });
        h.run();
        let (words, button) = (h.get_by_label("This is a template.").rect(), h.get_by_label("New document from it").rect());
        assert!((words.center().y - button.center().y).abs() < 1.5, "{words:?} {button:?}");
    }

    #[test]
    fn a_strips_button_stays_on_a_narrow_page() {
        let words = "Backups stopped. The last good one is from 14 December. The backup disk is full.";
        let mut h = Harness::builder().with_size(vec2(360.0, 200.0)).build_ui(|ui| {
            notice_strip_button(ui, &Look::LIGHT, None, words, "Open Settings");
        });
        h.run();
        let (words, button) = (h.get_by_label(words).rect(), h.get_by_label("Open Settings").rect());
        assert!(button.right() <= 360.0 && words.right() <= button.left(), "{words:?} {button:?}");
    }

    /// The segmented switch: one part per label, a click on the other part reports it.
    #[test]
    fn segmented_switch_reports_the_clicked_part() {
        let mut h = Harness::builder().with_size(vec2(400.0, 80.0)).build_ui_state(
            |ui, chosen: &mut usize| {
                let (picked, _) = segmented(ui, &Look::LIGHT, &["This folder", "Include subfolders"], *chosen, &[110.0, 156.0]);
                if let Some(i) = picked {
                    *chosen = i;
                }
            },
            1usize,
        );
        h.run();
        let this = h.get_by_label("This folder").rect();
        let all = h.get_by_label("Include subfolders").rect();
        assert!((this.width() - 110.0).abs() < 1.0 && all.left() >= this.right() - 0.5, "{this:?} {all:?}");
        h.get_by_label("This folder").click();
        h.run();
        assert_eq!(*h.state(), 0);
        // The arrow keys move between the halves while one has the focus.
        h.key_press(egui::Key::ArrowRight);
        h.run();
        assert_eq!(*h.state(), 1, "ArrowRight");
        h.key_press(egui::Key::ArrowLeft);
        h.run();
        assert_eq!(*h.state(), 0, "ArrowLeft");
    }

    /// A greyed menu row with a reason: clicking it keeps the context menu open and shows the
    /// reason (touch has no hover). Before the fix the click closed the menu, note and all.
    #[test]
    fn click_on_greyed_row_keeps_menu_open_and_shows_reason() {
        let mut h = Harness::new_ui(|ui| {
            let r = ui.add(egui::Button::new("Item"));
            r.context_menu(|ui| {
                let look = Look::pick(false);
                menu_row_reason(ui, look, None, "Share…", "", false, "Why not");
                menu_row(ui, look, None, "Open", "", true);
            });
        });
        h.run();
        h.get_by_label("Item").click_secondary();
        h.run();
        assert!(h.query_by_label("Open").is_some(), "menu opened");
        h.get_by_label("Share…").click();
        h.run();
        assert!(h.query_by_label("Open").is_some(), "menu still open after clicking the greyed row");
        assert!(h.query_by_label("Why not").is_some(), "reason shown after the click");
    }
}

// ---------------------------------------------------------------- overflow toolbar (card 52)

/// Room kept for the "..." (More) button at the right end of an [`overflow_toolbar`]: Docs' `MORE`.
pub const MORE_WIDTH: f32 = 34.0;
/// Width assumed for an item that has not been drawn yet (before the first frame measures it).
pub const GUESSED_ITEM_WIDTH: f32 = 40.0;

/// Where an [`overflow_toolbar`] item is being drawn: in the bar, or in the "..." menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Bar,
    Menu,
}

/// A toolbar item's drawing closure.
pub type DrawFn<'a> = Box<dyn FnMut(&mut Ui, Place) + 'a>;

/// One unit of an [`overflow_toolbar`]: a single button (Sheets) or a whole group of buttons
/// (Docs, Slides). A unit is never split: it is in the bar or in the menu, whole.
pub struct ToolbarItem<'a> {
    /// A stable name (for the caller's test-hook target).
    pub name: &'a str,
    /// Draws the unit. In [`Place::Bar`] it is drawn inline; in [`Place::Menu`] it gets the menu's
    /// `Ui` (draw a [`menu_row`] with the same click action, label and icon, or the group itself,
    /// as Docs does).
    pub draw: DrawFn<'a>,
}

/// What [`overflow_toolbar`] did this frame, for the caller's test hook.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolbarOut {
    /// How many items are in the bar.
    pub shown: usize,
    /// How many items went into the menu.
    pub hidden: usize,
    /// Where the "..." button was drawn (`None` when nothing is hidden). Register it as a target.
    pub more: Option<egui::Rect>,
}

/// Which of the `widths` (left to right, each including its trailing gap) stay in `room` pixels.
/// All of them when they fit; otherwise as many as fit in `room - more`: the ones in `first` leave
/// first, in that order, then the others from the last item backwards. Items are whole units, so
/// groups are never cut. Never fewer than one when there is anything to show: "..." alone would hide
/// every tool. An unmeasured item (width 0 or less) counts as [`GUESSED_ITEM_WIDTH`].
pub fn fitting(widths: &[f32], room: f32, more: f32, first: &[usize]) -> Vec<bool> {
    let w = |x: f32| if x > 0.0 { x } else { GUESSED_ITEM_WIDTH };
    let mut stays = vec![true; widths.len()];
    let mut used: f32 = widths.iter().map(|x| w(*x)).sum();
    if used <= room {
        return stays;
    }
    let mut left = widths.len();
    for i in first.iter().copied().chain((0..widths.len()).rev()) {
        if used <= room - more || left <= 1 {
            break;
        }
        if let (Some(stay @ true), Some(x)) = (stays.get_mut(i), widths.get(i)) {
            *stay = false;
            used -= w(*x);
            left -= 1;
        }
    }
    stays
}

/// How many of the `widths` stay when they leave from the last one backwards ([`fitting`]).
pub fn fit_count(widths: &[f32], room: f32, more: f32) -> usize {
    fitting(widths, room, more, &[]).into_iter().filter(|stays| *stays).count()
}

/// A toolbar that lays its `items` out left to right and, when the width runs out, moves the last
/// ones into a "..." (More) button at the right end, one look in Sheets, Docs and Slides (card 129):
/// the button and its three dots are drawn here, not by the app. `reserve_right` is width kept
/// free at the right (Docs' mode box and arrow). Item widths are measured as drawn and remembered in
/// egui's memory under `id_salt`; the first frame uses guesses and repaints when a width changed,
/// so a wrong guess lasts one frame. Clicks on hidden items act exactly like the bar's.
pub fn overflow_toolbar(ui: &mut Ui, look: &Look, id_salt: &str, reserve_right: f32, items: &mut [ToolbarItem<'_>]) -> ToolbarOut {
    overflow_toolbar_by(ui, look, id_salt, reserve_right, &[], items)
}

/// [`overflow_toolbar`] in which the items at the places in `first` leave the bar before the others do
/// ([`fitting`]). In the menu all of them stand in the order of the bar.
pub fn overflow_toolbar_by(
    ui: &mut Ui,
    look: &Look,
    id_salt: &str,
    reserve_right: f32,
    first: &[usize],
    items: &mut [ToolbarItem<'_>],
) -> ToolbarOut {
    let id = ui.scope_id().with(("overflow_toolbar", id_salt));
    let before: Option<Vec<f32>> = ui.data(|d| d.get_temp(id));
    let mut widths = before.clone().unwrap_or_default();
    widths.resize(items.len(), 0.0);
    let room = ui.available_width() - reserve_right;
    let stays = fitting(&widths, room, MORE_WIDTH, first);
    let in_bar = |i: usize| stays.get(i).copied().unwrap_or(true);
    let shown = stays.iter().filter(|s| **s).count();
    let mut out = ToolbarOut { shown, hidden: items.len() - shown, more: None };
    ui.horizontal(|ui| {
        for (i, it) in items.iter_mut().enumerate().filter(|(i, _)| in_bar(*i)) {
            let x = ui.cursor().left();
            (it.draw)(ui, Place::Bar);
            widths[i] = ui.cursor().left() - x;
        }
        if shown < items.len() {
            let menu = |ui: &mut Ui| {
                menu_style(ui, look, 320.0);
                for (_, it) in items.iter_mut().enumerate().filter(|(i, _)| !in_bar(*i)) {
                    (it.draw)(ui, Place::Menu);
                }
            };
            let (rect, r) = ui.allocate_exact_size(vec2(MORE_WIDTH - 2.0, size::ROW_HEIGHT - 4.0), Sense::click());
            if r.hovered() {
                ui.painter().rect_filled(rect, CornerRadius::same(radius::BUTTON), look.hover);
            }
            for dx in [-6.0, 0.0, 6.0] {
                ui.painter().circle_filled(rect.center() + vec2(dx, 0.0), 1.8, look.text);
            }
            let r = r.on_hover_text("More");
            egui::Popup::menu(&r).show(menu);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "More"));
            out.more = Some(r.rect);
        }
    });
    if before.as_deref() != Some(&widths[..]) {
        ui.data_mut(|d| d.insert_temp(id, widths));
        ui.ctx().request_repaint();
    }
    out
}

// ---------------------------------------------------------------- dialogs

/// A dialog's buttons: [`space::XL`] - [`space::S`] above, right-aligned, [`space::S`] apart, in
/// `labels` order, so Cancel sits left of the main button. The last one is the main button,
/// greyed out when `main_enabled` is false. Returns every button's response, in `labels` order.
pub fn dialog_footer(ui: &mut Ui, look: &Look, labels: &[&str], main_enabled: bool) -> Vec<Response> {
    footer(ui, labels, |i, l| if i + 1 == labels.len() { (primary_button(look, l), main_enabled) } else { (secondary_button(look, l), true) })
}

/// [`dialog_footer`] with each button's own enabled state (`enabled[i]`, missing = on), e.g. a
/// greyed Share left of Close for a viewer (share_rule).
pub fn dialog_footer_each(ui: &mut Ui, look: &Look, labels: &[&str], enabled: &[bool]) -> Vec<Response> {
    footer(ui, labels, |i, l| {
        let on = enabled.get(i).copied().unwrap_or(true);
        (if i + 1 == labels.len() { primary_button(look, l) } else { secondary_button(look, l) }, on)
    })
}

fn footer(ui: &mut Ui, labels: &[&str], pick: impl Fn(usize, &str) -> (Pill, bool)) -> Vec<Response> {
    footer_left(ui, labels, pick, |_| ()).1
}

/// [`footer`] with something at the left edge of the same row.
fn footer_left<R>(ui: &mut Ui, labels: &[&str], pick: impl Fn(usize, &str) -> (Pill, bool), left: impl FnOnce(&mut Ui) -> R) -> (R, Vec<Response>) {
    ui.add_space(space::XL - space::S);
    let mut out = Vec::with_capacity(labels.len());
    let row = ui.allocate_ui_with_layout(vec2(ui.available_width(), size::BUTTON_HEIGHT), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        // Right to left: the last (main) button first, so it ends up at the right edge.
        for (i, l) in labels.iter().enumerate().rev() {
            let (b, enabled) = pick(i, l);
            out.push(ui.add_enabled(enabled, b));
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), left).inner
    });
    out.reverse();
    (row.inner, out)
}

/// [`dialog_footer`] with one more (secondary) button at the LEFT edge of the same row, e.g. the
/// Share window's "Copy link" left of Cancel / Done. Returns the left button, then the others in
/// `labels` order.
pub fn dialog_footer_left(ui: &mut Ui, look: &Look, left: &str, labels: &[&str], main_enabled: bool) -> (Response, Vec<Response>) {
    dialog_footer_left_with(ui, look, secondary_button(look, left), labels, main_enabled)
}

/// [`dialog_footer_left`] with a ready-made left button (e.g. Copy link with its link icon).
pub fn dialog_footer_left_with(ui: &mut Ui, look: &Look, left: Pill, labels: &[&str], main_enabled: bool) -> (Response, Vec<Response>) {
    dialog_footer_left_ui(ui, look, labels, main_enabled, |ui| ui.add(left))
}

/// [`dialog_footer_left`] with anything at the left edge ("+ New field" and a quiet "Deleted (2)").
pub fn dialog_footer_left_ui<R>(
    ui: &mut Ui,
    look: &Look,
    labels: &[&str],
    main_enabled: bool,
    left: impl FnOnce(&mut Ui) -> R,
) -> (R, Vec<Response>) {
    let main = labels.len();
    footer_left(ui, labels, |i, l| if i + 1 == main { (primary_button(look, l), main_enabled) } else { (secondary_button(look, l), true) }, left)
}

/// [`dialog_footer_left`] with a dim note on the left instead of a button ("They'll see it under
/// Shared with me"); returns the note's rect and the buttons.
pub fn dialog_footer_note(ui: &mut Ui, look: &Look, note: &str, labels: &[&str], main_enabled: bool) -> (Rect, Vec<Response>) {
    let (rect, _, b) = dialog_footer_rich(ui, look, [note, "", ""], None, labels, main_enabled);
    (rect, b)
}

/// A quiet text-only button: accent text, no fill or outline, the same height as a pill ("Clear"
/// left of Cancel in a picker's footer).
pub fn text_button(look: &Look, label: &str) -> Pill {
    Pill { fill: Color32::TRANSPARENT, stroke: Stroke::NONE, ..secondary_button(look, label) }
}

/// [`text_button`] in the danger colour ("Turn off" beside a share link): a quiet destructive
/// action in a list row.
pub fn danger_text_button(look: &Look, label: &str) -> Pill {
    Pill { text: look.danger, ..text_button(look, label) }
}

/// An outlined pill in the danger colour, no fill ("Stop sharing with everyone…" under a
/// sharing panel): destructive, but not the main action of the view.
pub fn danger_outline_button(look: &Look, label: &str) -> Pill {
    Pill { fill: Color32::TRANSPARENT, text: look.danger, stroke: Stroke::new(1.0, look.danger), ..secondary_button(look, label) }
}

/// [`dialog_footer_note`] with the note's middle part in bold text colour (`[before, bold,
/// after]`, e.g. "Picked: " **"Janice Hyde + 4 unnamed"** " · 48 pictures") and an optional
/// [`text_button`] between the note and the buttons ("Clear"). The note is cut with … when it
/// does not fit. Returns the note's rect, the text button and the buttons in `labels` order.
pub fn dialog_footer_rich(
    ui: &mut Ui,
    look: &Look,
    note: [&str; 3],
    link: Option<&str>,
    labels: &[&str],
    main_enabled: bool,
) -> (Rect, Option<Response>, Vec<Response>) {
    ui.add_space(space::XL - space::S);
    let mut out = Vec::with_capacity(labels.len());
    let mut linked = None;
    let bold = crate::header::bold(ui.ctx(), text::NOTE);
    let row = ui.allocate_ui_with_layout(vec2(ui.available_width(), size::BUTTON_HEIGHT), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        for (i, l) in labels.iter().enumerate().rev() {
            let main = i + 1 == labels.len();
            let b = if main { primary_button(look, l) } else { secondary_button(look, l) };
            out.push(ui.add_enabled(!main || main_enabled, b));
        }
        if let Some(l) = link {
            linked = Some(ui.add(text_button(look, l)));
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let mut job = egui::text::LayoutJob::default();
            let plain = ui_font(ui.style(), text::NOTE);
            for (i, part) in note.iter().enumerate() {
                if part.is_empty() {
                    continue;
                }
                let (font, color) = if i == 1 { (bold.clone(), look.text) } else { (plain.clone(), look.dim) };
                job.append(part, 0.0, egui::TextFormat { font_id: font, color, ..Default::default() });
            }
            ui.add(egui::Label::new(job).truncate()).rect
        })
        .inner
    });
    out.reverse();
    (row.inner, linked, out)
}

/// A small rounded label ("New", "Selected (12)"): accent-tinted when `on`, outlined otherwise.
/// Clickable (the caller decides whether a click means anything).
/// A chip outlined and written in one colour (card 319: amber "Why the others lost" reasons).
pub fn tone_chip(label: &str, ink: Color32) -> egui::Button<'static> {
    egui::Button::new(RichText::new(label.to_string()).size(text::NOTE).color(ink))
        .fill(Color32::TRANSPARENT)
        .stroke(egui::Stroke::new(1.0, ink))
        .corner_radius(CornerRadius::same(12))
        .min_size(vec2(0.0, 22.0))
}

/// The "kept" green (card 319): green means only kept; GREEN / GREEN_ON_DARK of the palette.
pub fn kept_colour(dark: bool) -> Color32 {
    if dark { Color32::from_rgb(0x6D, 0xD5, 0x8C) } else { Color32::from_rgb(0x14, 0x6C, 0x2E) }
}

pub fn chip(look: &Look, label: &str, on: bool) -> egui::Button<'static> {
    let (fill, ink) = if on { (look.selected, look.accent) } else { (Color32::TRANSPARENT, look.text) };
    egui::Button::new(RichText::new(label.to_string()).size(text::NOTE).color(ink))
        .fill(fill)
        .stroke(if on { egui::Stroke::NONE } else { egui::Stroke::new(1.0, look.edge) })
        .corner_radius(CornerRadius::same(12))
        .min_size(vec2(0.0, 22.0))
}

/// A question that is NOT destructive enough for red ("Discard changes?"): title, one line, then
/// `keep` (secondary) and the blue `action` button. Same answers and rects as [`confirm_dialog_at`].
pub fn question_dialog(ctx: &egui::Context, look: &Look, id: &str, title: &str, line: &str, keep: &str, action: &str) -> (Confirm, Vec<egui::Rect>) {
    let (picked, rects, closed) = question_dialog_parts(ctx, look, id, title, line, keep, action, 312.0, |_| {});
    let answer = match picked {
        Some(1) => Confirm::Yes,
        Some(_) => Confirm::Cancel,
        None if closed => Confirm::Cancel,
        None => Confirm::Open,
    };
    (answer, rects)
}

/// A [`question_dialog`] with `extra` drawn under the line (a small table, a note), that must be
/// answered with one of its two buttons: Escape or a click outside answers nothing. Returns the
/// clicked button (0 = `keep`, 1 = the blue `action`) and both buttons' places (card 142 slice 4).
#[allow(clippy::too_many_arguments)]
pub fn question_dialog_with(
    ctx: &egui::Context,
    look: &Look,
    id: &str,
    title: &str,
    line: &str,
    keep: &str,
    action: &str,
    extra: impl FnOnce(&mut Ui),
) -> (Option<usize>, Vec<egui::Rect>) {
    let (picked, rects, _) = question_dialog_parts(ctx, look, id, title, line, keep, action, 420.0, extra);
    (picked, rects)
}

/// A [`question_dialog_with`] that may be left unanswered: also whether Escape or a click outside closed it
/// (card 586: the question then waits where it was asked from).
#[allow(clippy::too_many_arguments)]
pub fn question_dialog_later(
    ctx: &egui::Context,
    look: &Look,
    id: &str,
    title: &str,
    line: &str,
    keep: &str,
    action: &str,
    extra: impl FnOnce(&mut Ui),
) -> (Option<usize>, Vec<egui::Rect>, bool) {
    question_dialog_parts(ctx, look, id, title, line, keep, action, 420.0, extra)
}

#[allow(clippy::too_many_arguments)]
fn question_dialog_parts(
    ctx: &egui::Context,
    look: &Look,
    id: &str,
    title: &str,
    line: &str,
    keep: &str,
    action: &str,
    width: f32,
    extra: impl FnOnce(&mut Ui),
) -> (Option<usize>, Vec<egui::Rect>, bool) {
    let frame = Frame::new()
        .fill(look.dialog)
        .inner_margin(Margin::same(space::XL as i8))
        .corner_radius(CornerRadius::same(DIALOG_RADIUS))
        .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: Color32::from_black_alpha(60) });
    let shown = egui::Modal::new(egui::Id::unique(("starbase_question", id))).frame(frame).show(ctx, |ui| {
        // Not wider than a phone.
        ui.set_width(width.min(ctx.content_rect().width() - 2.0 * space::XL - space::L));
        ui.label(RichText::new(title).size(text::TITLE).color(look.text));
        ui.add_space(space::M);
        dim_sentence(ui, look, line);
        extra(ui);
        let buttons = [secondary_button(look, keep), primary_button(look, action)];
        if buttons.iter().map(|b| b.width(ui)).sum::<f32>() + space::S <= ui.available_width() {
            return dialog_footer(ui, look, &[keep, action], true);
        }
        // One under the other, the main one first.
        ui.add_space(space::XL - space::S);
        let [keep, action] = buttons;
        ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
            ui.spacing_mut().item_spacing.y = space::S;
            let action = ui.add(action);
            vec![ui.add(keep), action]
        })
        .inner
    });
    let rects = shown.inner.iter().map(|r| r.rect).collect();
    let picked = shown.inner.iter().position(Response::clicked);
    (picked, rects, shown.should_close())
}

/// What the user did with a [`confirm_dialog`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirm {
    /// Still open.
    Open,
    /// Cancel, Escape or a click outside.
    Cancel,
    /// The red action button.
    Yes,
}

/// What a [`confirm_dialog_with`] asks, and how wide it is.
#[derive(Clone, Copy, Debug)]
pub struct Question<'a> {
    pub title: &'a str,
    /// Shown when the pointer rests on the title; empty: nothing.
    pub hover: &'a str,
    pub line: &'a str,
    /// The red button's word.
    pub action: &'a str,
    /// Whether the red button can be pressed: not before what it does is on the screen.
    pub ready: bool,
    pub width: f32,
}

impl<'a> Question<'a> {
    pub fn new(title: &'a str, line: &'a str, action: &'a str) -> Self {
        Question { title, hover: "", line, action, ready: true, width: 360.0 }
    }
}

/// The window of [`confirm_dialog_with`] and [`wait_dialog_at`]: a title, one line, then what `rest` draws.
fn confirm_window(
    ctx: &egui::Context,
    look: &Look,
    id: &str,
    q: &Question<'_>,
    rest: impl FnOnce(&mut Ui) -> Vec<Response>,
) -> egui::ModalResponse<Vec<Response>> {
    let frame = Frame::new()
        .fill(look.dialog)
        .inner_margin(Margin::same(space::XL as i8))
        .corner_radius(CornerRadius::same(DIALOG_RADIUS))
        .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: Color32::from_black_alpha(60) });
    egui::Modal::new(egui::Id::unique(("starbase_confirm", id))).frame(frame).backdrop_color(scrim()).show(ctx, |ui| {
        ui.set_width(q.width);
        let title = ui.label(RichText::new(q.title).size(text::TITLE).color(look.text));
        if !q.hover.is_empty() {
            title.on_hover_text(q.hover);
        }
        ui.add_space(space::M);
        dim_sentence(ui, look, q.line);
        rest(ui)
    })
}

/// A window over the page while something runs that the page must wait for, with a Cancel (also Esc) if `cancel`.
/// A click beside it does nothing. Also says where the button is (for test hooks).
pub fn wait_dialog_at(ctx: &egui::Context, look: &Look, id: &str, title: &str, line: &str, cancel: bool) -> (Confirm, Vec<egui::Rect>) {
    let shown = confirm_window(ctx, look, id, &Question::new(title, line, ""), |ui| {
        if cancel { footer(ui, &["Cancel"], |_, l| (secondary_button(look, l), true)) } else { Vec::new() }
    });
    let rects = shown.inner.iter().map(|r| r.rect).collect();
    let stop = cancel && (shown.inner.first().is_some_and(Response::clicked) || ctx.input(|i| i.key_pressed(egui::Key::Escape)));
    (if stop { Confirm::Cancel } else { Confirm::Open }, rects)
}

/// A confirm dialog for something that can't be undone ("Delete forever"): a title, one line,
/// then Cancel and the red `action` button at the bottom right. [`DIALOG_RADIUS`] corners.
pub fn confirm_dialog(ctx: &egui::Context, look: &Look, id: &str, title: &str, line: &str, action: &str) -> Confirm {
    confirm_dialog_at(ctx, look, id, title, line, action).0
}

/// [`confirm_dialog`] that also says where its Cancel and action buttons are (for test hooks).
pub fn confirm_dialog_at(ctx: &egui::Context, look: &Look, id: &str, title: &str, line: &str, action: &str) -> (Confirm, Vec<egui::Rect>) {
    confirm_dialog_with(ctx, look, id, &Question::new(title, line, action), |_| {})
}

/// [`confirm_dialog_at`] with `extra` drawn under the line (a checkbox such as "for everyone"; what is long
/// goes in a [`window_scroll`], so that the buttons stay in view).
pub fn confirm_dialog_with(ctx: &egui::Context, look: &Look, id: &str, q: &Question<'_>, extra: impl FnOnce(&mut Ui)) -> (Confirm, Vec<egui::Rect>) {
    let shown = confirm_window(ctx, look, id, q, |ui| {
        extra(ui);
        let labels = ["Cancel", q.action];
        footer(ui, &labels, |i, l| if i == 1 { (danger_button(look, l), q.ready) } else { (secondary_button(look, l), true) })
    });
    let rects = shown.inner.iter().map(|r| r.rect).collect();
    let answer = if shown.inner.get(1).is_some_and(Response::clicked) {
        Confirm::Yes
    } else if shown.inner.first().is_some_and(Response::clicked) || shown.should_close() {
        Confirm::Cancel
    } else {
        Confirm::Open
    };
    (answer, rects)
}

/// One line of text that never wraps: anything wider than `max_w` is cut with "…" (tree rows,
/// list rows, any long name in a fixed-height row). Returns the galley and whether it was cut, so
/// the caller can show the full text on hover.
pub fn one_line(painter: &egui::Painter, text: &str, font: egui::FontId, color: Color32, max_w: f32) -> (std::sync::Arc<egui::Galley>, bool) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(0.0));
    let g = painter.layout_job(job);
    let cut = g.elided;
    (g, cut)
}

/// The last character a galley actually draws (after any "…" cut), for tests and test hooks.
pub fn last_char(g: &egui::Galley) -> Option<char> {
    g.rows.last().and_then(|r| r.glyphs.last()).map(|x| x.chr)
}

#[cfg(test)]
mod tests {
    /// One source: a saved colour reaches comments ("Name (user)") and history dots (username),
    /// a rename (new display name) keeps it, and an account without one is hashed by username.
    #[test]
    fn account_colour_is_one_per_account() {
        let saved = crate::people::css(crate::people::PALETTE[3]);
        super::know_person("ann", &saved);
        let want = super::rgb(crate::people::PALETTE[3]);
        assert_eq!(super::person_colour(&saved, "Ann"), want, "avatar");
        assert_eq!(super::account_colour("Ann Lee (ann)"), want, "comment");
        assert_eq!(super::account_colour("ann"), want, "history dot");
        assert_eq!(super::account_colour("Annie Renamed (ann)"), want, "after a rename");
        assert_eq!(super::account_colour("Bob (bob)"), super::rgb(crate::people::person_colour("bob")), "no saved colour: username");
        assert_eq!(super::account_colour("Guest Gail"), super::rgb(crate::people::person_colour("Guest Gail")), "guest: name");
    }

    use super::*;
    use crate::half_written::WindowField;

    /// Card 198: a name box on one tile of a wrapped grid (even with a very long name typed) keeps
    /// the tile's width and moves no other tile or row.
    #[test]
    fn a_field_at_a_tile_never_moves_the_grid() {
        fn grid(edit_on: Option<usize>, text: &mut String) -> (Vec<Rect>, Option<Rect>) {
            let ctx = egui::Context::default();
            let (mut tiles, mut field) = (Vec::new(), None);
            for _ in 0..2 {
                tiles.clear();
                let mut out = ctx.run_ui(
                    egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(640.0, 600.0))), ..Default::default() },
                    |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(16.0, 8.0);
                            for i in 0..10 {
                                let (r, _) = ui.allocate_exact_size(vec2(144.0, 184.0), Sense::click());
                                tiles.push(r);
                                if edit_on == Some(i) {
                                    let at = Rect::from_min_size(r.min + vec2(0.0, 132.0), vec2(144.0, 26.0));
                                    let id = egui::Id::unique("name");
                                    let f = line_field_at(ui, &Look::DARK, at, &mut WindowField(text), id, 14.0, "Name");
                                    field = Some(f.rect);
                                }
                            }
                        });
                    },
                );
                out.textures_delta.clear();
            }
            (tiles, field)
        }
        let (before, _) = grid(None, &mut String::new());
        let mut long = "A very long name typed into the box ".repeat(4);
        let (during, field) = grid(Some(4), &mut long);
        assert_eq!(before, during, "every tile stays put while a name is typed");
        let field = field.expect("field drawn");
        assert_eq!(field.width(), 144.0, "the box is the tile's width");
        assert!(before[4].contains_rect(field), "the box stays inside its tile");
        let tops: Vec<f32> = during.iter().map(|r| r.top()).collect();
        assert_eq!(tops[..4], [tops[0]; 4], "first row level");
        assert_eq!(tops[4..8], [tops[4]; 4], "second row level, not staggered");
    }

    #[test]
    fn one_line_cuts_long_names_with_an_ellipsis() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let p = ui.painter().clone();
            let font = egui::FontId::proportional(14.0);
            let long = "x".repeat(150);
            for w in [200.0, 600.0] {
                let (short, cut) = one_line(&p, "Holidays", font.clone(), Color32::WHITE, w);
                assert!(!cut);
                let (g, cut) = one_line(&p, &long, font.clone(), Color32::WHITE, w);
                assert!(cut, "150 characters are cut at {w}");
                assert_eq!(g.rows.len(), 1, "one line at {w}");
                assert!((g.size().y - short.size().y).abs() < 0.5, "same height as a short name");
                assert!(g.size().x <= w + 0.5);
                assert_eq!(last_char(&g), Some('…'), "ends in an ellipsis at {w}");
            }
        });
        out.textures_delta.clear();
    }

    fn lum(c: Color32) -> u32 {
        (u32::from(c.r()) * 3 + u32::from(c.g()) * 6 + u32::from(c.b())) / 10
    }

    #[test]
    fn looks_are_light_and_dark() {
        let (l, d) = (Look::LIGHT, Look::DARK);
        assert!(lum(l.card) > 200 && lum(l.text) < 60, "light: dark text on a light card");
        assert!(lum(d.card) < 60 && lum(d.text) > 200, "dark: light text on a dark card");
        assert!(lum(l.dim) > lum(l.text) && lum(d.dim) < lum(d.text), "placeholders are dimmer than text");
        assert_eq!(Look::pick(true), &Look::DARK);
        assert_eq!(Look::pick(false), &Look::LIGHT);
    }

    #[test]
    fn every_piece_takes_the_token_sizes() {
        for look in [&Look::LIGHT, &Look::DARK] {
            let ctx = egui::Context::default();
            let mut rects = Vec::new();
            let (mut a, mut b, mut c) = (String::new(), String::new(), String::new());
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                rects.push(("page", page_title(ui, look, "Albums").rect));
                rects.push(("section", section_title(ui, look, "Recent").rect));
                rects.push(("primary", ui.add(primary_button(look, "New")).rect));
                rects.push(("secondary", ui.add(secondary_button(look, "Cancel")).rect));
                rects.push(("field", text_field(ui, look, "a", &mut WindowField(&mut a), "Name").rect));
                rects.push(("area", text_area(ui, look, "b", &mut WindowField(&mut b), "Take a note…").rect));
                rects.push(("search", search_field(ui, look, "c", &mut c, "Search").rect));
                rects.push(("row", list_row(ui, look, "Board", Some("Folder"), false).rect));
                assert!(empty_state(ui, look, "Nothing yet", "Make one.", Some("New")).is_some());
            });
            out.textures_delta.clear();
            let get = |name: &str| rects.iter().find(|(n, _)| *n == name).unwrap().1;
            assert!(get("page").height() > get("section").height(), "{rects:?}");
            assert!(get("section").height() > 0.0);
            for name in ["primary", "secondary"] {
                assert!(get(name).height() >= size::BUTTON_HEIGHT - 0.5, "{name}: {rects:?}");
                assert!(get(name).width() >= BUTTON_MIN_WIDTH - 0.5, "{name}: {rects:?}");
            }
            assert!((get("row").height() - LIST_ROW_HEIGHT).abs() < 0.5, "{rects:?}");
            assert!(get("row").width() > 100.0, "rows take the full width: {rects:?}");
            for name in ["field", "area", "search"] {
                assert!(get(name).height() > 10.0, "{name}: {rects:?}");
            }
        }
    }

    fn run(ctx: &egui::Context, f: impl FnMut(&mut Ui)) {
        let mut out = ctx.run_ui(egui::RawInput::default(), f);
        out.textures_delta.clear();
    }

    #[test]
    fn empty_page_centres_main_and_secondary_buttons() {
        for look in [&Look::LIGHT, &Look::DARK] {
            let ctx = egui::Context::default();
            let (mut both, mut one, mut none, mut mid) = (None, None, None, 0.0);
            run(&ctx, |ui| {
                mid = ui.max_rect().center().x;
                both = Some(empty_page(ui, look, None, "Show this folder as photos?", "Line.", Some("Turn on"), Some("Show as files")));
                one = Some(empty_page(ui, look, None, "Face grouping is off", "Line.", None, Some("Turn on in Settings")));
                none = Some(empty_page(ui, look, None, "No matches", "Line.", None, None));
            });
            let both = both.unwrap();
            let (m, s) = (both.main.unwrap().rect, both.second.unwrap().rect);
            assert!(m.right() <= s.left(), "main left of secondary: {m:?} {s:?}");
            assert!((m.top() - s.top()).abs() < 0.5, "one row");
            assert!(((m.left() + s.right()) / 2.0 - mid).abs() < 1.0, "the pair is centred");
            assert!((m.height() - size::BUTTON_HEIGHT).abs() < 0.5);
            let one = one.unwrap();
            assert!(one.main.is_none() && ((one.second.unwrap().rect.center().x) - mid).abs() < 1.0);
            let none = none.unwrap();
            assert!(none.main.is_none() && none.second.is_none());
        }
    }

    #[test]
    fn menu_rows_are_full_width_and_greyable() {
        for look in [&Look::LIGHT, &Look::DARK] {
            let ctx = egui::Context::default();
            let mut rows = Vec::new();
            run(&ctx, |ui| {
                menu_style(ui, look, 320.0);
                rows.push(menu_row(ui, look, None, "Rename", "Ctrl+R", true));
                rows.push(menu_row(ui, look, None, "Paste", "", false));
                rows.push(menu_row_danger(ui, look, None, "Move to bin", "Delete", true));
            });
            for r in &rows {
                assert!((r.rect.height() - MENU_ROW_HEIGHT).abs() < 0.5, "{:?}", r.rect);
                assert!((r.rect.width() - 320.0).abs() < 0.5, "rows fill the menu: {:?}", r.rect);
            }
            assert!(!rows[1].enabled(), "a row that can't be used is greyed, not hidden");
            assert!(rows[0].enabled() && rows[2].enabled());
            assert!(rows[2].rect.top() > rows[0].rect.top(), "the bin row comes last");
        }
        assert_ne!(Look::LIGHT.danger, Look::LIGHT.text);
        assert!(Look::LIGHT.danger.r() > Look::LIGHT.danger.g() && Look::DARK.danger.r() > Look::DARK.danger.g(), "danger is red");
    }

    #[test]
    fn footer_puts_cancel_left_of_the_main_button_at_the_right() {
        let ctx = egui::Context::default();
        let mut got = Vec::new();
        let mut width = 0.0;
        run(&ctx, |ui| {
            width = ui.max_rect().right();
            got = dialog_footer(ui, &Look::LIGHT, &["Cancel", "Save"], false);
        });
        assert_eq!(got.len(), 2);
        let (cancel, save) = (got[0].rect, got[1].rect);
        assert!(cancel.right() <= save.left(), "Cancel left of Save: {cancel:?} {save:?}");
        assert!((save.left() - cancel.right() - space::S).abs() < 0.5, "8 px apart");
        assert!((save.right() - width).abs() < 0.5, "right-aligned: {save:?} vs {width}");
        assert!(got[0].enabled() && !got[1].enabled(), "the main button can be greyed out");
    }

    #[test]
    fn confirm_dialog_stays_open_until_answered() {
        let ctx = egui::Context::default();
        let mut answer = Confirm::Cancel;
        for _ in 0..2 {
            run(&ctx, |ui| answer = confirm_dialog(ui.ctx(), &Look::DARK, "bin", "Delete forever?", "This can't be undone.", "Delete forever"));
        }
        assert_eq!(answer, Confirm::Open);
    }

    #[test]
    fn quiet_and_sized_pills() {
        let ctx = egui::Context::default();
        let (mut q, mut p) = (egui::Rect::NOTHING, egui::Rect::NOTHING);
        run(&ctx, |ui| {
            q = ui.add(quiet_button(&Look::LIGHT, None, "Sort", true)).rect;
            p = ui.add(secondary_button(&Look::LIGHT, "Go").min_size(vec2(0.0, size::BUTTON_HEIGHT))).rect;
            assert!(empty_state_with_icon(ui, &Look::LIGHT, None, "Empty", "", None).is_none());
        });
        assert!(q.height() >= size::ROW_HEIGHT - 0.5 && q.width() >= size::ROW_HEIGHT - 0.5, "{q:?}");
        assert!(p.width() < BUTTON_MIN_WIDTH, "min_size replaces the usual minimum width: {p:?}");
        assert_eq!(danger_button(&Look::LIGHT, "Delete forever").label(), "Delete forever");
    }

    #[test]
    fn the_items_named_first_leave_before_the_last_ones() {
        let w = [50.0; 5];
        let stay = |room| fitting(&w, room, 30.0, &[1, 3]);
        assert_eq!(stay(250.0), [true; 5]);
        assert_eq!(stay(249.0), [true, false, true, true, true]);
        assert_eq!(stay(180.0), [true, false, true, false, true]);
        assert_eq!(stay(130.0), [true, false, true, false, false], "then from the right");
        assert_eq!(stay(10.0), [true, false, false, false, false], "one always stays");
    }

    #[test]
    fn fit_count_hides_from_the_last_item_and_keeps_groups_whole() {
        // Docs' five groups (its remembered widths), 2000 px down to 300 px.
        let g = [151.0, 79.0, 95.0, 125.0, 155.0];
        let total: f32 = g.iter().sum();
        assert_eq!(fit_count(&g, 2000.0, MORE_WIDTH), 5, "wide: nothing hidden");
        assert_eq!(fit_count(&g, total, MORE_WIDTH), 5, "exactly enough room: nothing hidden");
        assert_eq!(fit_count(&g, total - 1.0, MORE_WIDTH), 4, "one pixel short: the last group moves");
        assert_eq!(fit_count(&g, 400.0, MORE_WIDTH), 3, "151+79+95 = 325 <= 366");
        let mut last = 5;
        for room in (300..=2000).rev().step_by(7) {
            let n = fit_count(&g, room as f32, MORE_WIDTH);
            assert!(n <= last, "narrowing never shows more items");
            assert!((1..=5).contains(&n), "never zero shown, never more than there are");
            let used: f32 = g[..n].iter().sum();
            assert!(n == 5 || used <= room as f32 - MORE_WIDTH, "shown items fit beside the More button");
            last = n;
        }
    }

    #[test]
    fn fit_count_edge_cases() {
        assert_eq!(fit_count(&[], 100.0, MORE_WIDTH), 0);
        assert_eq!(fit_count(&[200.0, 50.0], 10.0, MORE_WIDTH), 1, "one item always stays in the bar");
        assert_eq!(fit_count(&[0.0, 0.0], 1000.0, MORE_WIDTH), 2, "unmeasured items use the guess");
        assert_eq!(fit_count(&[0.0; 10], 200.0, MORE_WIDTH), 4, "10 guessed items of 40: 4 fit beside More");
        assert_eq!(fit_count(&[30.0; 20], 500.0, MORE_WIDTH), 15, "single buttons (Sheets)");
    }

    #[test]
    fn overflow_toolbar_puts_the_rest_in_more() {
        let ctx = egui::Context::default();
        let mut outs = Vec::new();
        for _ in 0..3 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_max_width(200.0);
                let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
                let mut items: Vec<ToolbarItem> = names
                    .iter()
                    .map(|n| ToolbarItem {
                        name: n,
                        draw: Box::new(move |ui: &mut Ui, _| {
                            ui.add_sized([50.0, 24.0], egui::Button::new(*n));
                        }),
                    })
                    .collect();
                outs.push(overflow_toolbar(ui, &Look::LIGHT, "t", 0.0, &mut items));
            });
            out.textures_delta.clear();
        }
        let o = outs.last().unwrap();
        assert!(o.shown >= 1 && o.shown < 8 && o.hidden == 8 - o.shown, "some items overflow: {o:?}");
        assert!(o.more.is_some(), "the More button is drawn");
    }
}

/// A picture with the small rounded corners of a thumbnail tile (the map's place markers).
pub fn small_round(img: egui::Image<'_>) -> egui::Image<'_> {
    img.corner_radius(4)
}

thread_local! {
    /// Avatars drawn in the last frames, `(name, #RRGGBB)`: for the apps' test hooks (one colour per person).
    static AVATARS: std::cell::RefCell<std::collections::BTreeMap<String, String>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// The colour of a person (see [`crate::people`]): their saved `#RRGGBB` when valid, else hashed from `key`.
pub fn person_colour(saved: &str, key: &str) -> Color32 {
    rgb(crate::people::fill(saved, key))
}

thread_local! {
    /// Saved colours of the accounts this app has seen (`username -> #RRGGBB`): the signed-in
    /// account, live people, share lists and version history. See [`account_colour`].
    static PEOPLE: std::cell::RefCell<std::collections::BTreeMap<String, String>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// Notes an account's saved colour (empty `saved` is ignored), so its comments and history dots
/// use it too.
pub fn know_person(username: &str, saved: &str) {
    if !username.trim().is_empty() && crate::people::parse(saved).is_some() {
        PEOPLE.with(|p| p.borrow_mut().insert(username.trim().to_string(), saved.to_string()));
    }
}

/// The saved colour of a known account ("" when unknown).
pub fn known_colour(username: &str) -> String {
    PEOPLE.with(|p| p.borrow().get(username.trim()).cloned().unwrap_or_default())
}

/// The ONE colour of a recorded author (a comment's "Name (username)" or history's username):
/// the account's saved colour when known, else `person_colour(username)`. A bare name that is no
/// known account (a guest, an old comment) is hashed by that name.
pub fn account_colour(author: &str) -> Color32 {
    let hex = account_hex(author);
    // For the test hooks: history dots show up as "dot:<author>" beside the avatars.
    AVATARS.with(|a| a.borrow_mut().insert(format!("dot:{}", author.trim()), crate::people::css(hex)));
    rgb(hex)
}

/// [`account_colour`] as `#RRGGBB`, for [`avatar`]'s `saved`.
pub fn account_css(author: &str) -> String {
    crate::people::css(account_hex(author))
}

fn account_hex(author: &str) -> crate::Hex {
    let (_, user) = crate::people::author_parts(author);
    let key = user.unwrap_or(author.trim());
    crate::people::fill(&known_colour(key), key)
}

/// A person's round letter icon: the first letter of `name` in white on their colour (`saved`,
/// else hashed from `name`). The one avatar every app draws; its colour passes 4.5:1 for the letter.
pub fn avatar(ui: &mut Ui, name: &str, saved: &str, size: f32) -> Response {
    let fill = crate::people::fill(saved, name);
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let p = ui.painter();
    p.circle_filled(rect.center(), size / 2.0, rgb(fill));
    p.text(rect.center(), egui::Align2::CENTER_CENTER, crate::people::initial(name), ui_font(ui.style(), size * 0.5), rgb(crate::people::INITIALS));
    let label = format!("Avatar {name}");
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    AVATARS.with(|a| a.borrow_mut().insert(name.to_string(), crate::people::css(fill)));
    r
}

/// The avatars drawn so far, name -> `#RRGGBB` (test hooks: the same person has the same colour in every app).
pub fn avatars_drawn() -> Vec<(String, String)> {
    AVATARS.with(|a| a.borrow().iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}

/// The house dropdown (card 159 mockup): a rounded box with a thin outline, the choice and the arrow,
/// one row high. `framed: false` shows the same menu as plain text + chevron (General access
/// "Restricted"). The menu's choices are added by `add`.
pub fn house_dropdown<R>(
    ui: &mut Ui,
    look: &Look,
    id: impl egui::AsIdSalt,
    width: f32,
    framed: bool,
    selected: RichText,
    add: impl FnOnce(&mut Ui) -> R,
) -> Response {
    ui.scope(|ui| {
        let s = ui.style_mut();
        s.spacing.button_padding = vec2(space::M, space::XS);
        s.spacing.interact_size.y = size::ROW_HEIGHT;
        // Room for five two-line choices without scrolling.
        s.spacing.combo_height = 320.0;
        let w = &mut s.visuals.widgets;
        for v in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            v.corner_radius = CornerRadius::same(radius::PANEL);
            v.expansion = 0.0;
            if framed {
                v.bg_stroke = Stroke::new(1.0, look.edge);
            } else {
                v.bg_stroke = Stroke::NONE;
            }
        }
        w.inactive.weak_bg_fill = if framed { look.card } else { Color32::TRANSPARENT };
        w.inactive.bg_fill = w.inactive.weak_bg_fill;
        w.hovered.weak_bg_fill = look.hover;
        let ink = look.dim;
        let mut c = egui::ComboBox::from_id_salt(id)
            .selected_text(selected)
            .icon(move |ui, r, _v, _open| paint_dropdown_arrow(ui.painter(), r.center(), ink));
        if framed {
            c = c.width(width);
        }
        c.show_ui(ui, add).response
    })
    .inner
}

/// The fold arrow of an open [`drill_row`]: a small down-pointing chevron centred in `r`.
fn chevron(ui: &Ui, r: Rect, c: Color32) {
    let s = r.width().min(r.height()).min(14.0) * 0.5;
    let m = r.center();
    let pts = vec![egui::pos2(m.x - s * 0.7, m.y - s * 0.35), egui::pos2(m.x, m.y + s * 0.35), egui::pos2(m.x + s * 0.7, m.y - s * 0.35)];
    ui.painter().add(egui::Shape::line(pts, Stroke::new(1.6, c)));
}

/// A row that opens more settings (the Share window's "Link settings" on a short window): an icon,
/// the title with a dim line under it, and a chevron at the right (pointing down while `open`).
/// Full width, a soft fill under the pointer. Click it like a button.
pub fn drill_row(ui: &mut Ui, look: &Look, icon: fn(&Ui, Rect, Color32), label: &str, sub: &str, open: bool) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, LIST_ROW_HEIGHT + space::M), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter().rect_filled(rect, CornerRadius::same(radius::FIELD), look.hover);
        }
        let x = rect.left() + space::XS;
        icon(ui, Rect::from_center_size(egui::pos2(x + ICON_SIZE / 2.0, rect.center().y), vec2(ICON_SIZE, ICON_SIZE) * 0.8), look.dim);
        let tx = x + ICON_SIZE + space::S;
        let p = ui.painter();
        p.text(egui::pos2(tx, rect.center().y - 1.0), egui::Align2::LEFT_BOTTOM, label, ui_font(ui.style(), text::BODY), look.text);
        p.text(egui::pos2(tx, rect.center().y + 1.0), egui::Align2::LEFT_TOP, sub, ui_font(ui.style(), text::NOTE), look.dim);
        let c = Rect::from_center_size(egui::pos2(rect.right() - space::S - 7.0, rect.center().y), vec2(14.0, 14.0));
        if open {
            chevron(ui, c, look.dim);
        } else {
            let m = c.center();
            let pts = vec![egui::pos2(m.x - 2.5, m.y - 5.0), egui::pos2(m.x + 2.5, m.y), egui::pos2(m.x - 2.5, m.y + 5.0)];
            ui.painter().add(egui::Shape::line(pts, Stroke::new(1.6, look.dim)));
        }
    }
    response
}

/// The wave under a misspelt word on a page or in a field.
pub const WAVE_SPELLING: Color32 = Color32::from_rgb(217, 48, 37);

/// A wavy line in `colour` along the bottom edge of `rect`: a misspelt word is [`WAVE_SPELLING`] (the same
/// in Sheets, Docs, the Kanban card fields and the notes editor).
pub fn wavy_underline(painter: &egui::Painter, rect: Rect, colour: Color32) {
    let y = rect.max.y - 1.0;
    let step = 2.5;
    let mut points = Vec::new();
    let mut x = rect.min.x;
    let mut up = false;
    while x < rect.max.x {
        points.push(egui::Pos2::new(x, if up { y - 1.5 } else { y }));
        x += step;
        up = !up;
    }
    points.push(egui::Pos2::new(rect.max.x, if up { y - 1.5 } else { y }));
    if points.len() >= 2 {
        painter.add(egui::Shape::line(points, egui::Stroke::new(1.2, colour)));
    }
}

#[cfg(test)]
#[path = "ui/field_name_tests.rs"]
mod field_name_tests;
