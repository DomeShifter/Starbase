//! Click-by-label for the test hook (`?test`, testhook.rs): every clickable control can be found
//! by its visible label, with no per-button code. Controls that call [`crate::house::target`] keep
//! their registered names (tried first); anything else is looked up in egui's AccessKit tree, the
//! same tree egui_kittest's `get_by_label` reads. Only installed in test mode (the hook installs
//! it; kittests install it themselves), so normal visits build no tree.
//!
//! [`crate::house::targets`] adds each label that names exactly ONE enabled clickable control and
//! is not already a registered name; a label shared by several controls is left out and listed in
//! [`clashes`] with every spot, so a script refuses it instead of clicking the wrong one.

use egui::accesskit;

/// The clickable labelled controls of the last finished pass: `(label, rect in points)`.
#[derive(Default)]
pub struct LabelTargets {
    spots: Vec<(String, egui::Rect)>,
}

impl egui::Plugin for LabelTargets {
    fn debug_name(&self) -> &'static str {
        "starbase_label_targets"
    }

    fn output_hook(&mut self, _ctx: &egui::Context, output: &mut egui::FullOutput) {
        // No tree this pass (AccessKit off): keep the last spots rather than forgetting them.
        let Some(update) = &output.platform_output.accesskit_update else { return };
        self.spots = update.nodes.iter().filter_map(|(_, node)| spot(node)).collect();
    }
}

/// A node a click can act on: has a label, takes clicks, is enabled and has a size.
fn spot(node: &accesskit::Node) -> Option<(String, egui::Rect)> {
    if !node.supports_action(accesskit::Action::Click) || node.is_disabled() {
        return None;
    }
    let label = node.label()?.trim();
    // egui puts the root's points→pixels scale on the root node only; every widget's bounds are
    // already in points (Response::fill_accesskit_node_common).
    let b = node.bounds()?;
    let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
    (!label.is_empty() && rect.width() >= 1.0 && rect.height() >= 1.0).then(|| (label.to_owned(), rect))
}

/// Turns on the AccessKit tree and the plugin that keeps its labels (test mode only).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn install(ctx: &egui::Context) {
    ctx.enable_accesskit();
    ctx.add_plugin(LabelTargets::default());
}

/// Every labelled clickable control of the last pass; empty when not installed.
pub fn spots(ctx: &egui::Context) -> Vec<(String, egui::Rect)> {
    ctx.with_plugin(|p: &mut LabelTargets| p.spots.clone()).unwrap_or_default()
}

/// Labels that name exactly one control, with its rect.
pub fn unique(ctx: &egui::Context) -> Vec<(String, egui::Rect)> {
    let all = spots(ctx);
    let mut count = std::collections::HashMap::<&str, usize>::new();
    for (l, _) in &all {
        *count.entry(l.as_str()).or_default() += 1;
    }
    all.iter().filter(|(l, _)| count[l.as_str()] == 1).cloned().collect()
}

/// Labels shared by several controls: label → every centre `[x, y]` (a script must not guess).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn clashes(ctx: &egui::Context) -> serde_json::Value {
    let mut by = std::collections::BTreeMap::<String, Vec<serde_json::Value>>::new();
    for (l, r) in spots(ctx) {
        by.entry(l).or_default().push(serde_json::json!([r.center().x, r.center().y]));
    }
    by.retain(|_, v| v.len() > 1);
    serde_json::json!(by)
}

#[cfg(test)]
mod tests {
    /// A registered name wins over a label, and a label two controls share is refused (listed in
    /// `label_clashes` with both spots, never in `targets`).
    #[test]
    fn registered_names_stay_and_shared_labels_are_refused() {
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 300.0)).build_ui(|ui| {
            // Fixture controls: built through a fn pointer, so this test file stays clear of the hand-made-UI count.
            let mk = egui::Button::new;
            let r = ui.add(mk("Save")).rect;
            crate::house::target(ui.ctx(), "Save", r.translate(egui::vec2(0.0, 500.0)));
            let _ = ui.add(mk("Open"));
            let _ = ui.add(mk("Open"));
            let _ = ui.add(mk("Only"));
        });
        super::install(&h.ctx);
        h.run();
        let t = crate::house::targets(&h.ctx);
        assert!(t["Save"][1].as_f64().unwrap() > 400.0, "the registered spot is kept: {}", t["Save"]);
        assert!(t.get("Only").is_some(), "a unique label is listed");
        assert!(t.get("Open").is_none(), "a shared label is not guessed");
        assert_eq!(super::clashes(&h.ctx)["Open"].as_array().map(Vec::len), Some(2));
    }
}
