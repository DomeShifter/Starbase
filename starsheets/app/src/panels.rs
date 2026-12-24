//! The side panels at the right of the sheet (conditional formatting, data validation, the chart
//! editor, named ranges, protected ranges, alternating colours, pivot tables): one shape for all of them, and the rule that only one
//! shows at a time (the one that just opened wins).

use egui::Ui;
use gridcraft_ui_egui::SheetApp;

use crate::altcolours::AltColoursPanel;
use crate::cfpanel::CfPanel;
use crate::chartpanel::ChartPanel;
use crate::dvpanel::DvPanel;
use crate::namespanel::NamesPanel;
use crate::ownsheet::{OwnSheet, Where};
use crate::pivotpanel::PivotPanel;
use crate::protectpanel::ProtectPanel;

/// One conditional-format / data-validation style side panel, in the shared frame (card #54):
/// header with title and close x, the body in a scroll area. Names the house targets
/// `<tag>:panel`, `<tag>:close` and `<tag>:grip`. Returns true when the x was pressed.
pub fn framed(ui: &mut Ui, id: &str, title: &str, tag: &str, body: impl FnOnce(&mut Ui)) -> bool {
    let area = ui.available_rect_before_wrap();
    crate::house::side_state(ui.ctx(), id);
    starbase_design::ui::reserve_side_room(ui, id, true);
    let mut open = true;
    let sp = starbase_design::ui::side_panel_on_top(ui.ctx(), crate::theme::look(), id, title, area, &mut open, |ui| {
        egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
            crate::house::form_style(ui);
            body(ui);
        });
    });
    if let Some(c) = &sp.close {
        crate::house::target(ui.ctx(), &format!("{tag}:close"), c.rect);
    }
    if let Some(g) = sp.grip {
        crate::house::target(ui.ctx(), &format!("{tag}:grip"), g);
    }
    crate::house::target(ui.ctx(), &format!("{tag}:panel"), sp.rect);
    if sp.changed {
        crate::house::remember_side(ui.ctx(), id);
    }
    !open
}

/// What every side panel does each frame.
pub trait SidePanel {
    /// Takes GridCraft's request to open its own dialog for this, and opens the panel instead.
    fn intercept(&mut self, app: &mut SheetApp, ctx: &egui::Context);
    /// Whether this frame's `intercept` opened it.
    fn just_opened(&self) -> bool;
    fn close(&mut self, app: &mut SheetApp);
    /// Another sheet came in front (card 554): what the panel has open belongs to the one before,
    /// so it closes and what was applied there stays.
    fn leave_sheet(&mut self) {}
    fn ui(&mut self, app: &mut SheetApp, ui: &mut Ui);
}

impl SidePanel for CfPanel {
    fn intercept(&mut self, app: &mut SheetApp, _ctx: &egui::Context) {
        let was = self.open;
        CfPanel::intercept(self, app);
        self.just_opened = self.open && !was;
    }
    fn just_opened(&self) -> bool {
        self.just_opened
    }
    fn close(&mut self, app: &mut SheetApp) {
        CfPanel::close(self, app);
    }
    fn leave_sheet(&mut self) {
        CfPanel::leave_sheet(self);
    }
    fn ui(&mut self, app: &mut SheetApp, ui: &mut Ui) {
        CfPanel::ui(self, app, ui);
    }
}

/// The panels whose `close` needs nothing from the app. `$leave`: their `leave_sheet`.
macro_rules! side_panel {
    ($t:ty, $intercept:expr, $leave:expr) => {
        impl SidePanel for $t {
            fn intercept(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
                let f: fn(&mut $t, &mut SheetApp, &egui::Context) = $intercept;
                f(self, app, ctx);
            }
            fn just_opened(&self) -> bool {
                self.just_opened
            }
            fn close(&mut self, _app: &mut SheetApp) {
                <$t>::close(self);
            }
            fn leave_sheet(&mut self) {
                let f: fn(&mut $t) = $leave;
                f(self);
            }
            fn ui(&mut self, app: &mut SheetApp, ui: &mut Ui) {
                <$t>::ui(self, app, ui);
            }
        }
    };
}

side_panel!(DvPanel, |p, app, ctx| p.intercept(app, ctx), DvPanel::leave_sheet);
side_panel!(ChartPanel, |p, app, ctx| p.intercept(app, ctx), ChartPanel::close);
// These two name the sheet in the box, and write only on Done.
side_panel!(NamesPanel, |p, app, _| p.intercept(app), |_| {});
side_panel!(ProtectPanel, |p, app, ctx| p.intercept(app, ctx), |_| {});
side_panel!(AltColoursPanel, |p, app, ctx| p.intercept(app, ctx), AltColoursPanel::close);
// Shows the pivot table under the active cell, so it follows by itself.
side_panel!(PivotPanel, |p, app, ctx| p.intercept(app, ctx), |_| {});

/// All the side panels.
#[derive(Default)]
pub struct SidePanels {
    pub cf: CfPanel,
    pub dv: DvPanel,
    pub chart: ChartPanel,
    pub names: NamesPanel,
    pub protect: ProtectPanel,
    pub alternating: AltColoursPanel,
    pub pivot: PivotPanel,
    /// The sheet they were last drawn on: what is open in them belongs to it.
    on: Option<OwnSheet>,
}

impl SidePanels {
    /// In the order they are drawn.
    fn all(&mut self) -> [&mut dyn SidePanel; 7] {
        [&mut self.cf, &mut self.dv, &mut self.chart, &mut self.names, &mut self.protect, &mut self.alternating, &mut self.pivot]
    }

    /// Opens a panel in place of GridCraft's dialog; if one opened, the others close. When two
    /// open in the same frame the chart editor wins, then named ranges, protected ranges,
    /// alternating colours, data validation, conditional formatting and the pivot table editor
    /// (it opens by itself when the active cell is in a pivot table).
    pub fn intercept(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        self.own_sheet(app);
        for p in self.all() {
            p.intercept(app, ctx);
        }
        const PRIORITY: [usize; 7] = [2, 3, 4, 5, 1, 0, 6];
        let mut panels = self.all();
        let Some(winner) = PRIORITY.into_iter().find(|&i| panels[i].just_opened()) else { return };
        for (i, p) in panels.iter_mut().enumerate() {
            if i != winner {
                p.close(app);
            }
        }
    }

    /// Before anything of theirs runs: closes what was open on another sheet.
    fn own_sheet(&mut self, app: &SheetApp) {
        let here = self.on.as_mut().map(|on| on.look(app) == Where::InFront);
        if here == Some(true) {
            return;
        }
        if here == Some(false) {
            for p in self.all() {
                p.leave_sheet();
            }
        }
        self.on = OwnSheet::in_front(app);
    }

    pub fn ui(&mut self, app: &mut SheetApp, ui: &mut Ui) {
        self.own_sheet(app);
        for p in self.all() {
            p.ui(app, ui);
        }
    }
}

#[cfg(test)]
mod frame_tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// Card 85: the cf and dv panels sit in the shared side-panel frame: a title, a close x and the
    /// one main button, all named as house targets so tests can find them.
    #[test]
    fn framed_panel_has_title_close_and_named_targets() {
        for (tag, title) in [
            ("cf", "Conditional format rules"),
            ("dv", "Data validation rules"),
            ("chart", "Chart editor"),
            ("names", "Named ranges"),
            ("protect", "Protected sheets and ranges"),
        ] {
            let closed = std::cell::Cell::new(false);
            let mut h = Harness::builder().with_size(egui::vec2(1400.0, 700.0)).build_ui(|ui| {
                let id = format!("test_{tag}");
                let c = super::framed(ui, &id, title, tag, |ui| {
                    crate::house::actions_gated(ui, &["Cancel", "Done"], true);
                });
                closed.set(closed.get() || c);
            });
            h.run();
            h.get_by_label(title);
            h.get_by_label("Done");
            let t = crate::house::targets(&h.ctx);
            for n in ["panel", "close", "grip"] {
                assert!(t.get(format!("{tag}:{n}")).is_some(), "{tag}:{n} in {t}");
            }
            assert!(!closed.get());
        }
    }
}
