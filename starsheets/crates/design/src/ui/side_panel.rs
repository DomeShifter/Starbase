//! The one right-hand side panel (card #54): Photos Info, Docs comments, version history and Kanban
//! card details all open in it. Same width, header (title + close ×) and edge everywhere; the edge
//! drags to resize. Each panel id keeps its width and whether it was open in egui memory
//! (persisted on desktop; the web app saves [`SideState::to_text`] in its own storage).
//!
//! On a wide window (over [`SIDE_PANEL_PUSH_FROM`]) an open panel pushes the content aside: the
//! caller leaves [`side_room`] free on the right. Narrower, it lies over the content with a soft
//! shadow.

use super::Look;
use crate::current::{space, text};
use egui::{Color32, CornerRadius, Id, Rect, Response, RichText, Sense, Stroke, Ui, pos2, vec2};

/// The width a side panel first opens at.
pub const SIDE_PANEL_WIDTH: f32 = 360.0;
/// The narrowest a side panel can be dragged.
pub const SIDE_PANEL_MIN_WIDTH: f32 = 280.0;
/// The widest a side panel can be dragged, as a share of the space it lives in.
pub const SIDE_PANEL_MAX_SHARE: f32 = 0.5;
/// Wider than this (points), an open panel pushes the content aside; narrower, it lies over it.
pub const SIDE_PANEL_PUSH_FROM: f32 = 1100.0;
/// The draggable strip on the panel's left edge.
const GRIP: f32 = 8.0;

/// What a side panel remembers: open or not, and its width in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SideState {
    pub open: bool,
    pub width: f32,
}

impl Default for SideState {
    fn default() -> SideState {
        SideState { open: false, width: SIDE_PANEL_WIDTH }
    }
}

impl SideState {
    /// `"1 360"`: open flag and width, for the web app's local storage.
    pub fn to_text(self) -> String {
        format!("{} {}", u8::from(self.open), self.width.round())
    }

    /// Reads [`Self::to_text`] back; `None` for anything else.
    pub fn from_text(t: &str) -> Option<SideState> {
        let mut it = t.split_whitespace();
        let open = match it.next()? {
            "1" => true,
            "0" => false,
            _ => return None,
        };
        let width = it.next()?.parse::<f32>().ok().filter(|w| w.is_finite() && *w > 0.0)?;
        if it.next().is_some() {
            return None;
        }
        Some(SideState { open, width })
    }
}

/// `width` kept between [`SIDE_PANEL_MIN_WIDTH`] and half of `area_width` (never wider than the area).
pub fn clamp_side_width(width: f32, area_width: f32) -> f32 {
    let w = if width.is_finite() { width } else { SIDE_PANEL_WIDTH };
    let max = (area_width * SIDE_PANEL_MAX_SHARE).max(SIDE_PANEL_MIN_WIDTH);
    w.clamp(SIDE_PANEL_MIN_WIDTH, max).min(area_width.max(0.0))
}

/// True when an open panel pushes the content aside in an area this wide; false = it overlays.
pub fn side_pushes(area_width: f32) -> bool {
    area_width > SIDE_PANEL_PUSH_FROM
}

fn key(id: &str) -> Id {
    Id::unique(("starbase-side-panel", id))
}

/// Gives panel `id` a set width (no drag-resize, no min/max): the version history panel sizes
/// itself to the window (card 151). `None` = the normal remembered, resizable width.
pub fn set_side_fixed(ctx: &egui::Context, id: &str, width: Option<f32>) {
    ctx.data_mut(|d| d.insert_temp(key(id).with("fixed"), width));
}

fn fixed(ctx: &egui::Context, id: &str) -> Option<f32> {
    ctx.data(|d| d.get_temp::<Option<f32>>(key(id).with("fixed"))).flatten().filter(|w| w.is_finite())
}

fn width_of(ctx: &egui::Context, id: &str, stored: f32, area_width: f32) -> f32 {
    fixed(ctx, id).map_or_else(|| clamp_side_width(stored, area_width), |w| w.clamp(0.0, area_width.max(0.0)))
}

/// Gives panel `id` its first width, used until the person resizes it (an app whose panel is
/// narrower than [`SIDE_PANEL_WIDTH`]). Does nothing once a state is remembered.
pub fn set_side_default(ctx: &egui::Context, id: &str, width: f32) {
    ctx.data_mut(|d| {
        if d.get_persisted::<(bool, f32)>(key(id)).is_none() {
            d.insert_persisted(key(id), (false, width));
        }
    });
}

/// The panel's remembered state (the default when never opened).
pub fn side_state(ctx: &egui::Context, id: &str) -> SideState {
    ctx.data_mut(|d| d.get_persisted::<(bool, f32)>(key(id))).map_or_else(SideState::default, |(open, width)| SideState { open, width })
}

/// Remembers the panel's state (also how a web app puts back what it saved).
pub fn set_side_state(ctx: &egui::Context, id: &str, s: SideState) {
    ctx.data_mut(|d| d.insert_persisted(key(id), (s.open, s.width)));
}

/// How much room to leave free on the right of an area this wide for panel `id`: its width when
/// it is `open` and pushes, else 0 (closed, or lying over the content).
pub fn side_room(ctx: &egui::Context, id: &str, area_width: f32, open: bool) -> f32 {
    if open && side_pushes(area_width) { width_of(ctx, id, side_state(ctx, id).width, area_width) } else { 0.0 }
}

/// The width panel `id` takes in an area this wide when open (pushing or not).
pub fn side_width(ctx: &egui::Context, id: &str, area_width: f32) -> f32 {
    width_of(ctx, id, side_state(ctx, id).width, area_width)
}

/// What [`side_panel`] did this frame.
pub struct SideOut<R> {
    /// The body's result; `None` when the panel is closed.
    pub inner: Option<R>,
    /// Where the panel was drawn (`Rect::NOTHING` when closed).
    pub rect: Rect,
    /// The close ×, for test targets.
    pub close: Option<Response>,
    /// The resize edge, for test targets.
    pub grip: Option<Rect>,
    /// It pushed the content aside (false: it lay over it).
    pub pushed: bool,
    pub width: f32,
    /// Opened, closed or resized this frame: a web app saves [`side_state`] now.
    pub changed: bool,
}

/// The right-hand side panel `id` inside `area` (its full height): a header with `title` and a
/// close × (none when `title` is empty), then `body`. `open` is the caller's switch (the × clears it); its value and the width
/// are remembered per `id`. Leave [`side_room`] free in `area` before calling, so a pushing panel
/// doesn't cover the content.
pub fn side_panel<R>(ui: &mut Ui, look: &Look, id: &str, title: &str, area: Rect, open: &mut bool, body: impl FnOnce(&mut Ui) -> R) -> SideOut<R> {
    let ctx = ui.ctx().clone();
    let mut st = side_state(&ctx, id);
    let mut changed = st.open != *open;
    st.open = *open;
    let pushed = side_pushes(area.width());
    let mut out = SideOut {
        inner: None,
        rect: Rect::NOTHING,
        close: None,
        grip: None,
        pushed,
        width: width_of(&ctx, id, st.width, area.width()),
        changed: false,
    };
    if !*open {
        if changed {
            set_side_state(&ctx, id, st);
        }
        out.changed = changed;
        return out;
    }
    let width = out.width;
    let rect = Rect::from_min_max(pos2(area.right() - width, area.top()), area.max);
    // Clicks and drags on the panel stay on it (not the content under an overlaying panel).
    ui.interact(rect, key(id).with("bg"), Sense::click_and_drag());
    let painter = ui.painter();
    if !pushed {
        let shadow = egui::epaint::Shadow { offset: [-2, 0], blur: 16, spread: 0, color: Color32::from_black_alpha(80) };
        painter.add(shadow.as_shape(rect, CornerRadius::ZERO));
    }
    painter.rect_filled(rect, 0, look.card);
    // The resize edge: drag left to widen, right to narrow.
    let grip = Rect::from_center_size(pos2(rect.left(), rect.center().y), vec2(GRIP, rect.height()));
    let g = ui.interact(grip, key(id).with("grip"), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    let edge = if g.hovered() || g.dragged() { Stroke::new(2.0, look.accent) } else { Stroke::new(1.0, look.edge) };
    ui.painter().vline(rect.left(), rect.y_range(), edge);
    if g.dragged() && fixed(&ctx, id).is_none() {
        let w = clamp_side_width(width - g.drag_delta().x, area.width());
        if w != st.width {
            st.width = w;
            changed = true;
        }
    }
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(space::L)).layout(egui::Layout::top_down(egui::Align::Min)));
    // An empty title means no header row (the caller has its own title bar and close).
    let close = panel_header(&mut c, look, title);
    let inner = body(&mut c);
    if close.as_ref().is_some_and(Response::clicked) {
        *open = false;
        st.open = false;
        changed = true;
    }
    if changed {
        set_side_state(&ctx, id, st);
    }
    SideOut { inner: Some(inner), rect, close, grip: Some(grip), pushed, width: width_of(&ctx, id, st.width, area.width()), changed }
}

/// [`side_panel`] on its own layer above the app's panels, so it lies over content that is drawn
/// after it (an overlaying panel stays on top). Same arguments and result as [`side_panel`].
pub fn side_panel_on_top<R>(
    ctx: &egui::Context,
    look: &Look,
    id: &str,
    title: &str,
    area: Rect,
    open: &mut bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> SideOut<R> {
    // The layer covers exactly the panel (card #109): egui finds the layer under the pointer by
    // the area's own rect, so a layer as big as the page took the page's clicks and wheel, and a
    // zero-sized one let the panel's own hover and scrolling fall through to the page.
    let width = if *open { side_width(ctx, id, area.width()) } else { 0.0 };
    egui::Area::new(key(id).with("layer"))
        .order(egui::Order::Middle)
        .fixed_pos(pos2(area.right() - width, area.top()))
        .constrain(false)
        .movable(false)
        .show(ctx, |ui| {
            ui.set_min_size(vec2(width, if *open { area.height() } else { 0.0 }));
            side_panel(ui, look, id, title, area, open, body)
        })
        .inner
}

/// A side panel body in two parts (card 171): `middle` fills the room above, `footer` is PINNED to
/// the bottom edge of `ui` and never scrolls off it. `state` is handed to both in turn, so they can
/// share what they edit. Call it from a [`side_panel`] body (or any [`Ui`] with a bounded height).
/// The footer's height is measured the frame before (a first frame guesses [`FOOTER_GUESS`]) and
/// the next frame is asked for when it changed. `middle` gets a `Ui` whose height is the room left.
pub fn with_pinned_footer<S>(ui: &mut Ui, state: &mut S, middle: impl FnOnce(&mut Ui, &mut S), footer: impl FnOnce(&mut Ui, &mut S)) {
    let rect = ui.available_rect_before_wrap();
    let id = ui.scope_id().with("pinned_footer_height");
    let guess = ui.ctx().data_mut(|d| d.get_temp::<f32>(id)).unwrap_or(FOOTER_GUESS);
    let h = guess.clamp(0.0, rect.height().max(0.0));
    let split = rect.bottom() - h;
    let layout = egui::Layout::top_down(egui::Align::Min);
    let mut mid = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(rect.min, pos2(rect.right(), split))).layout(layout));
    middle(&mut mid, state);
    let mut foot = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(rect.left(), split), rect.max)).layout(layout));
    footer(&mut foot, state);
    let measured = foot.min_rect().height();
    if (measured - guess).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(id, measured));
        ui.ctx().request_repaint();
    }
    ui.allocate_rect(rect, Sense::hover());
}

/// The footer height assumed before the first frame has measured it.
pub const FOOTER_GUESS: f32 = 64.0;

/// Leaves the room panel `id` needs on the right of `ui` (an empty right-hand egui panel) when it
/// is open and pushes; returns that room (0 = nothing reserved).
pub fn reserve_side_room(ui: &mut Ui, id: &str, open: bool) -> f32 {
    let area = ui.available_rect_before_wrap();
    let room = side_room(ui.ctx(), id, area.width(), open);
    if room > 0.0 {
        egui::Panel::right(key(id).with("room"))
            .resizable(false)
            .show_separator_line(false)
            .exact_size(room)
            .frame(egui::Frame::NONE)
            .show(ui, |_| ());
    }
    room
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_footer_sits_at_the_bottom_whatever_the_middle_holds() {
        use egui_kittest::Harness;
        for (w, h, rows) in [(360.0, 720.0, 3), (360.0, 480.0, 60)] {
            let seen = std::cell::Cell::new(Rect::NOTHING);
            let mut harness = Harness::builder().with_size(vec2(w, h)).build_ui(|ui| {
                with_pinned_footer(
                    ui,
                    &mut (),
                    |ui, ()| {
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            for i in 0..rows {
                                ui.label(format!("row {i}"));
                            }
                        });
                    },
                    |ui, ()| {
                        seen.set(ui.button("Footer").rect);
                    },
                );
            });
            harness.run();
            let r = seen.get();
            assert!(r.bottom() <= h && r.bottom() > h - 40.0, "footer not at the bottom at {w}x{h}: {r:?}");
        }
    }

    #[test]
    fn width_is_clamped() {
        // (asked, area) → shown
        for (w, area, want) in [
            (360.0, 1600.0, 360.0),
            (100.0, 1600.0, SIDE_PANEL_MIN_WIDTH),
            (2000.0, 1600.0, 800.0),
            (500.0, 900.0, 450.0),
            (360.0, 500.0, 280.0),
            (360.0, 200.0, 200.0),
            (f32::NAN, 1600.0, SIDE_PANEL_WIDTH),
            (f32::INFINITY, 1600.0, SIDE_PANEL_WIDTH),
        ] {
            assert_eq!(clamp_side_width(w, area), want, "w={w} area={area}");
        }
    }

    #[test]
    fn pushes_on_wide_overlays_on_narrow() {
        for (area, push) in [(1920.0, true), (1101.0, true), (1100.0, false), (800.0, false), (0.0, false)] {
            assert_eq!(side_pushes(area), push, "area={area}");
        }
    }

    #[test]
    fn state_text_round_trips() {
        for s in [SideState::default(), SideState { open: true, width: 412.0 }] {
            assert_eq!(SideState::from_text(&s.to_text()), Some(s));
        }
        for bad in ["", "1", "2 300", "1 x", "1 -5", "1 NaN", "1 300 9"] {
            assert_eq!(SideState::from_text(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn room_only_when_open_and_wide() {
        let ctx = egui::Context::default();
        set_side_state(&ctx, "t", SideState { open: true, width: 400.0 });
        assert_eq!(side_room(&ctx, "t", 1600.0, true), 400.0);
        assert_eq!(side_room(&ctx, "t", 1600.0, false), 0.0);
        assert_eq!(side_room(&ctx, "t", 1000.0, true), 0.0, "narrow: overlays");
        assert_eq!(side_state(&ctx, "other"), SideState::default());
    }

    #[test]
    fn panel_remembers_open_and_close() {
        let ctx = egui::Context::default();
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 900.0));
        let mut open = true;
        let mut out = None;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            out = Some(side_panel(ui, &Look::DARK, "p", "Info", area, &mut open, |_| 7));
        })
        .textures_delta
        .clear();
        let out = out.unwrap();
        assert_eq!(out.inner, Some(7));
        assert!(out.changed && out.pushed);
        assert_eq!(out.rect.width(), SIDE_PANEL_WIDTH);
        assert!(side_state(&ctx, "p").open);
        open = false;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let o = side_panel(ui, &Look::DARK, "p", "Info", area, &mut open, |_| 7);
            assert!(o.inner.is_none() && o.changed);
        })
        .textures_delta
        .clear();
        assert!(!side_state(&ctx, "p").open);
    }

    #[test]
    fn the_layer_on_top_covers_the_panel_and_not_the_page() {
        let ctx = egui::Context::default();
        let area = Rect::from_min_size(pos2(0.0, 40.0), vec2(1600.0, 860.0));
        for open in [true, false] {
            for _ in 0..3 {
                let mut o = open;
                ctx.run_ui(egui::RawInput::default(), |ui| {
                    side_panel_on_top(ui.ctx(), &Look::DARK, "top", "Info", area, &mut o, |_| ());
                })
                .textures_delta
                .clear();
            }
            let layer = |p| ctx.layer_id_at(p).map(|l| l.order);
            assert_ne!(layer(pos2(400.0, 400.0)), Some(egui::Order::Middle), "open={open}: the page is not under the panel's layer");
            let on_panel = layer(pos2(1600.0 - SIDE_PANEL_WIDTH / 2.0, 400.0));
            assert_eq!(on_panel == Some(egui::Order::Middle), open, "open={open}: the panel's own layer is under the pointer only while it is open");
        }
    }
}

/// How much of the page a [`bottom_sheet`] may take, at most.
pub const SHEET_MAX: f32 = 0.45;

/// The side panel on a narrow window (card 236): a sheet across the bottom of `area`, no taller
/// than [`SHEET_MAX`] of it, on its own layer over the content, with the same header (title and
/// close ×) as [`side_panel`]. Same arguments and result; it never pushes and has no grip.
pub fn bottom_sheet<R>(
    ctx: &egui::Context,
    look: &Look,
    id: &str,
    title: &str,
    area: Rect,
    open: &mut bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> SideOut<R> {
    let mut out = SideOut { inner: None, rect: Rect::NOTHING, close: None, grip: None, pushed: false, width: area.width(), changed: false };
    if !*open {
        return out;
    }
    let h = (area.height() * SHEET_MAX).floor();
    let rect = Rect::from_min_max(pos2(area.left(), area.bottom() - h), area.max);
    let corners = CornerRadius { nw: 16, ne: 16, ..Default::default() };
    let (inner, close) = egui::Area::new(key(id).with("sheet"))
        .order(egui::Order::Middle)
        .fixed_pos(rect.min)
        .constrain(false)
        .movable(false)
        .show(ctx, |ui| {
            ui.set_min_size(rect.size());
            ui.interact(rect, key(id).with("sheet_bg"), Sense::click_and_drag());
            let shadow = egui::epaint::Shadow { offset: [0, -2], blur: 16, spread: 0, color: Color32::from_black_alpha(80) };
            ui.painter().add(shadow.as_shape(rect, corners));
            ui.painter().rect_filled(rect, corners, look.card);
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(space::L)).layout(egui::Layout::top_down(egui::Align::Min)));
            c.set_clip_rect(rect);
            let close = panel_header(&mut c, look, title);
            (body(&mut c), close)
        })
        .inner;
    if close.as_ref().is_some_and(Response::clicked) {
        *open = false;
        out.changed = true;
    }
    out.inner = Some(inner);
    out.close = close;
    out.rect = rect;
    out
}

/// A panel's header row: the title and a close × (nothing when `title` is empty).
fn panel_header(c: &mut Ui, look: &Look, title: &str) -> Option<Response> {
    if title.is_empty() {
        return None;
    }
    let mut close = None;
    c.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.add_space(space::S); // centres the title on the 36 px close button
            ui.label(RichText::new(title).size(text::PANEL_TITLE).color(look.text));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            close = Some(super::close_button(ui, look, &format!("Close {title}")));
        });
    });
    c.add_space(space::S);
    close
}
starsheets-check[ct105/b236]: cargo fmt -p starsheets -p starbase-design; echo fmt=$?
cargo clippy -q -p starsheets -p starbase-design --target wasm32-unknown-unknown -- -D warnings 2>&1 | grep -v 'deprecated\|^ *-->\s*upstream' ; echo clippy=${PIPESTATUS[0]}
cargo test -q -p starsheets home:: 2>&1 | tail -40; echo test=${PIPESTATUS[0]}
cargo test -q -p starbase-design 2>&1 | tail -15; echo dtest=${PIPESTATUS[0]}
echo @@FMT
for f in app/src/home/actions.rs app/src/home/items.rs app/src/home/mod.rs app/src/home/panel.rs app/src/home/sharing.rs app/src/home/test.rs app/src/home/undo.rs crates/design/src/ui.rs crates/design/src/ui/access.rs crates/design/src/ui/side_panel.rs; do echo "@@FILE $f"; cat $f; done took 672s
