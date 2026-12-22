//! The commands that can lose what cells hold, and the question each asks first, however it is
//! chosen (menu, toolbar, Search the menus): cards 413 and 414. The engine works out what would be
//! lost (`merge_plan`, `split_plan`) and refuses to lose it unless told to, so the question here and
//! the server's own check go by the same rule.
//!
//! Merging works the Google Sheets way: Merge all, Merge vertically, Merge horizontally and Unmerge,
//! each greyed out when it can't apply to the selection. Each merged cell keeps the first value,
//! wherever it stood; the "Heads up!" warning comes when others would go, with "Don't show this
//! again for 5 minutes". Data › Split text to columns leaves cells with formulas as they are and says
//! how many, and asks before it writes over filled cells.

use gridcraft_engine::cmd::data::{SplitPlan, split_plan};
use gridcraft_engine::cmd::format::{MergePlan, merge_plan};
use gridcraft_engine::core::RangeRef;
use gridcraft_ui_egui::SheetApp;
use serde_json::{Value as Json, json};

const SPLIT: &str = "data.textToColumns";
const SPLIT_TITLE: &str = "Split text to columns";

/// Asks for one of these commands, through egui's memory ([`request`] sets it).
const REQUEST: &str = "starsheets_merge";

/// The open question: the command, where, and what it would lose. A yes is a yes to just that.
#[derive(Clone, Debug, PartialEq)]
struct Ask {
    cmd: String,
    /// The sheet and the selected ranges.
    place: (String, Vec<RangeRef>),
    /// The plan's own sum of the cells that would be lost and what they hold.
    lost: String,
    what: What,
}

#[derive(Clone, Debug, PartialEq)]
enum What {
    Merge {
        values: bool,
        comments: bool,
    },
    /// How many filled cells the split writes over.
    Split {
        filled: usize,
    },
}

#[derive(Default)]
pub struct MergeGuard {
    pending: Option<Ask>,
    dont_ask: bool,
    /// When (in seconds, egui's clock) the merge warning may show again.
    quiet_until: f64,
    /// Whether that yes was about values too, or only about comments.
    quiet_values: bool,
}

/// The merge commands, greyed out by [`enabled`].
pub fn is_merge(id: &str) -> bool {
    matches!(id, "home.mergeCells" | "home.mergeDown" | "home.mergeAcross" | "home.unmergeCells")
}

/// Whether a command has to come through here ([`request`]) instead of running at once.
pub fn handles(id: &str) -> bool {
    is_merge(id) || id == SPLIT
}

/// Runs a command that [`handles`] on this or the next frame, after its question if it has one.
pub fn request(ctx: &egui::Context, id: &str) {
    ctx.data_mut(|m| m.insert_temp(egui::Id::unique(REQUEST), id.to_string()));
    ctx.request_repaint();
}

/// Whether a merge command can do anything to the selection (as Sheets greys out the rest).
pub fn enabled(app: &SheetApp, cmd: &str) -> bool {
    let Some(d) = app.session.active() else { return false };
    let ranges = &d.selection.ranges;
    match cmd {
        "home.unmergeCells" => d.wb.active().is_some_and(|sh| sh.merges.iter().any(|m| ranges.iter().any(|r| m.intersects(r)))),
        "home.mergeDown" => ranges.iter().any(|r| r.end.row > r.start.row),
        "home.mergeAcross" => ranges.iter().any(|r| r.end.col > r.start.col),
        _ => ranges.iter().any(|r| !r.is_single()),
    }
}

/// What a merge command would do to the selection.
fn merging(app: &SheetApp, cmd: &str) -> MergePlan {
    let how = match cmd {
        "home.mergeDown" => "down",
        "home.mergeAcross" => "across",
        _ => "cells",
    };
    let Some(d) = app.session.active() else { return MergePlan::default() };
    d.wb.active().map(|sh| merge_plan(sh, &d.selection.ranges, how)).unwrap_or_default()
}

/// What splitting the selection's first column at tabs would do.
fn splitting(app: &SheetApp) -> SplitPlan {
    let Some(d) = app.session.active() else { return SplitPlan::default() };
    let range = d.selection.ranges.first().copied().unwrap_or_default();
    d.wb.active().map(|sh| split_plan(sh, range, &['\t'], false)).unwrap_or_default()
}

/// The sheet and ranges a command would work on.
fn place(app: &SheetApp) -> (String, Vec<RangeRef>) {
    let Some(d) = app.session.active() else { return Default::default() };
    (d.wb.active().map(|sh| sh.name.clone()).unwrap_or_default(), d.selection.ranges.clone())
}

/// What `cmd` would lose now, if it can be done at all and would lose something.
fn question(app: &SheetApp, cmd: &str) -> Option<Ask> {
    let (lost, what) = if cmd == SPLIT {
        let plan = splitting(app);
        let asks = plan.split > 0 && plan.blocked.is_none() && plan.filled > 0;
        asks.then_some((plan.lost, What::Split { filled: plan.filled }))?
    } else {
        let plan = merging(app, cmd);
        plan.loses().then_some((plan.lost, What::Merge { values: plan.loses_values, comments: plan.hides_comments }))?
    };
    Some(Ask { cmd: cmd.into(), place: place(app), lost, what })
}

/// Runs `cmd`: with a yes to losing `agreed`, or losing nothing. The engine refuses anything else,
/// on the server too, where someone's typing may have arrived first.
fn run(app: &mut SheetApp, cmd: &str, agreed: Option<&str>) {
    let params = agreed.map_or(json!({"overwrite": false}), |a| json!({"overwrite": true, "agreed": a}));
    if cmd == SPLIT {
        let plan = splitting(app);
        split(app, &plan, params);
    } else {
        app.run_or_alert(cmd, params);
    }
}

/// "1 cell", "3 cells".
fn cells(n: usize) -> String {
    if n == 1 { "1 cell".into() } else { format!("{n} cells") }
}

/// Splits, and says what was left as it is.
fn split(app: &mut SheetApp, plan: &SplitPlan, params: Json) {
    if plan.split > 0 {
        app.run_or_alert(SPLIT, params);
        if app.message.is_some() {
            return;
        }
    }
    let formulas = match plan.formulas {
        0 => String::new(),
        1 => "1 cell with a formula was left as it is.".into(),
        n => format!("{n} cells with formulas were left as they are."),
    };
    let said = match (plan.split, formulas.is_empty()) {
        (0, true) => "No text with a tab in it was found, so nothing was split.".to_string(),
        (0, false) => format!("No text with a tab in it was found, so nothing was split. {formulas}"),
        (_, true) => return,
        (_, false) => formulas,
    };
    app.message = Some((SPLIT_TITLE.into(), said));
}

impl MergeGuard {
    /// Runs `cmd`, or asks first when it would lose something.
    fn start(&mut self, app: &mut SheetApp, cmd: &str, now: f64) {
        if cmd == "home.unmergeCells" {
            return app.run_or_alert(cmd, json!({}));
        }
        let Some(ask) = question(app, cmd) else { return run(app, cmd, None) };
        let quiet = match ask.what {
            What::Merge { values, .. } => now < self.quiet_until && (self.quiet_values || !values),
            What::Split { .. } => false,
        };
        if quiet {
            return run(app, cmd, Some(&ask.lost));
        }
        self.dont_ask = false;
        self.pending = Some(ask);
    }

    /// The person said yes to `ask`. Someone else may have typed there, or moved the cells, since:
    /// then it asks again, about what would be lost now.
    fn go_on(&mut self, app: &mut SheetApp, ask: Ask, now: f64) {
        match question(app, &ask.cmd) {
            Some(new) if new == ask => {
                if let What::Merge { values, .. } = ask.what
                    && self.dont_ask
                {
                    (self.quiet_until, self.quiet_values) = (now + 300.0, values);
                }
                run(app, &ask.cmd, Some(&ask.lost));
            }
            Some(new) => {
                self.dont_ask = false;
                self.pending = Some(new);
            }
            None => {
                let done = if ask.cmd == SPLIT { "split" } else { "merged" };
                let said = format!("The cells changed while the question was open, so nothing was {done}. Check them and try again.");
                app.message = Some(("Nothing was changed".into(), said));
            }
        }
    }

    pub fn ui(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if let Some(cmd) = ctx.data_mut(|m| m.remove_temp::<String>(egui::Id::unique(REQUEST))) {
            self.start(app, &cmd, now);
        }
        let Some(ask) = self.pending.clone() else { return };
        let mut answer = None;
        let mut closed = false;
        crate::house::dialog(ctx, "starsheets_merge_warning", 460.0, "Heads up!", Some(&mut closed), |ui| {
            let yes = match &ask.what {
                What::Merge { values, comments } => {
                    if *values {
                        crate::house::text(ui, "Merging cells will only preserve the top-leftmost value. Merge anyway?");
                    }
                    if *comments {
                        let end = if *values { "" } else { " Merge anyway?" };
                        crate::house::text(ui, &format!("Comments and notes on the other cells are hidden until you unmerge.{end}"));
                    }
                    ui.checkbox(&mut self.dont_ask, "Don't show this again for 5 minutes");
                    "Merge"
                }
                What::Split { filled } => {
                    crate::house::text(ui, &format!("Splitting will replace what is in {} to the right. Split anyway?", cells(*filled)));
                    "Split"
                }
            };
            match crate::house::actions(ui, &["Cancel", yes]) {
                Some(0) => answer = Some(false),
                Some(_) => answer = Some(true),
                None => {}
            }
            if starbase_design::typing::escape_pressed(ui.ctx()) {
                answer = Some(false);
            }
        });
        if closed {
            answer = Some(false);
        }
        if let Some(yes) = answer {
            self.pending = None;
            if yes {
                self.go_on(app, ask, now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use gridcraft_engine::Session;
    use gridcraft_engine::core::{CellRef, RangeRef, Value};
    use serde_json::json;

    #[test]
    fn a_single_value_moves_to_the_merged_cell() {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.execute("cell.set", json!({ "cell": "B1", "input": "kept" })).unwrap();
        // What merge() sends for A1:B1 with only B1 filled.
        s.execute("home.mergeCells", json!({ "range": "A1:B1", "moves": [["B1", "A1"]] })).unwrap();
        let sh = s.active().unwrap().wb.active().unwrap();
        assert_eq!(sh.value(CellRef::parse("A1").unwrap()), Value::text("kept"));
        assert_eq!(sh.merges.len(), 1);
    }

    #[test]
    fn one_undo_puts_a_moved_value_back() {
        // To-do row 65: undoing the merge left the value in the top-left cell.
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.execute("cell.set", json!({ "cell": "B2", "input": "kept" })).unwrap();
        s.execute("home.mergeCells", json!({ "range": "A1:B2", "moves": [["B2", "A1"]] })).unwrap();
        s.execute("edit.undo", json!({})).unwrap();
        let sh = s.active().unwrap().wb.active().unwrap();
        assert_eq!(sh.value(CellRef::parse("B2").unwrap()), Value::text("kept"));
        assert_eq!(sh.value(CellRef::parse("A1").unwrap()), Value::Empty);
        assert!(sh.merges.is_empty());
    }

    #[test]
    fn merge_vertically_makes_one_block_per_column() {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        for (c, v) in [("A1", "1"), ("A2", "2"), ("B1", "3"), ("B2", "4")] {
            s.execute("cell.set", json!({"cell": c, "input": v})).unwrap();
        }
        s.execute("home.mergeDown", json!({"range": "A1:B2"})).unwrap();
        let sh = s.active().unwrap().wb.active().unwrap().clone();
        let mut merges: Vec<String> = sh.merges.iter().map(RangeRef::a1).collect();
        merges.sort();
        assert_eq!(merges, ["A1:A2", "B1:B2"]);
        assert_eq!(sh.value(CellRef::parse("B1").unwrap()), Value::number(3.0));
        assert_eq!(sh.value(CellRef::parse("A2").unwrap()), Value::Empty);
    }
}
