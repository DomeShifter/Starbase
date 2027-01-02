//! Card 631: the commands behind the window Image options (`image_window.rs`), added to the session's list as
//! the borders' are (`borders.rs`): all that Save changes is one undo step, and Reset image squeezes nothing.

use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::Pos;
use wordcraft_doc::para::InlineObject;
use wordcraft_engine::cmd::canvas::selected_member;
use wordcraft_engine::cmd::objects::{fit_size, picked_objects, selected_all};
use wordcraft_engine::cmd::page::apply::STALE;
use wordcraft_engine::cmd::parse_pos;
use wordcraft_engine::{CmdError, CmdResult, Registry, Session};

/// Changes the one selected image, all in one step.
pub const APPLY: &str = "picture.options";
const RESET: &str = "picture.reset";
/// WordCraft's own reset: it takes the crop off and leaves the frame as the crop made it.
const RESET_ONLY: &str = "picture.resetInItsFrame";

/// The parts of [`APPLY`] and who does each, in this order: the window's sizes are of the image as it was, and only
/// an image that stands beside the text can move with it.
const PARTS: [(&str, &str); 5] = [
    ("size", "picture.size"),
    ("turn", "arrange.rotation"),
    ("wrap", "arrange.wrap"),
    ("moveWithText", "arrange.moveWithText"),
    ("alt", "object.altText"),
];

/// Adds our commands to `s`, once.
pub fn install(s: &mut Session) {
    if s.registry.get(APPLY).is_some() {
        return;
    }
    let Some(reset_only) = s.registry.get(RESET).cloned() else { return };
    let mut specs = s.registry.all().to_vec();
    for spec in &mut specs {
        if spec.id == RESET {
            spec.run = reset;
        }
    }
    let mut apply_all = reset_only.clone();
    (apply_all.id, apply_all.label, apply_all.run) = (APPLY, "Image options", apply);
    apply_all.params = r#"{"size"?: as picture.size, "turn"?: as arrange.rotation, "wrap"?: as arrange.wrap, "moveWithText"?: {"value": bool}, "alt"?: as object.altText, "document"?: id, "revision"?: n, "at"?: position (refused when the image isn't there or the document is another one by now)}"#;
    specs.push(apply_all);
    specs.push(wordcraft_engine::CommandSpec { id: RESET_ONLY, ..reset_only });
    s.registry = Arc::new(Registry::new(specs));
}

/// The selected image, when it is the only thing chosen and doesn't stand in a drawing.
pub fn one(s: &Session) -> Option<(Pos, InlineObject)> {
    if selected_member(s).is_some() || picked_objects(s).len() > 1 {
        return None;
    }
    let mut all = selected_all(s, 2);
    let only = if all.len() == 1 { all.pop() } else { None };
    only.filter(|(_, o)| matches!(o, InlineObject::Image { .. }))
}

fn apply(s: &mut Session, v: &Value) -> CmdResult {
    let other = |key: &str, now: u64| v.get(key).is_some_and(|x| x.as_u64() != Some(now));
    let (at, _) = one(s).ok_or_else(|| CmdError::Disabled("select one image first".into()))?;
    let elsewhere = v.get("at").is_some_and(|x| parse_pos(x).as_ref() != Some(&at));
    if other("document", s.document_id()) || other("revision", s.rev()) || elsewhere {
        return Err(CmdError::Failed(STALE.into()));
    }
    let mut again = serde_json::Map::new();
    for (part, command) in PARTS {
        let Some(p) = v.get(part) else { continue };
        // Before the first too: each belongs to the step of this command.
        s.join_next_undo();
        s.run(command, p)?;
        again.insert(part.into(), p.clone());
    }
    if again.is_empty() {
        return Err(CmdError::Params("nothing to change is given".into()));
    }
    // The parts noted themselves. Repeat does all of it, on another image.
    s.last_command = Some((APPLY.into(), again.into()));
    Ok(json!({}))
}

/// Reset image. What was cropped away comes back round what shows, which keeps its size.
fn reset(s: &mut Session, _: &Value) -> CmdResult {
    let (_, o) = wordcraft_engine::cmd::objects::selected(s).ok_or_else(|| CmdError::Disabled("no picture".into()))?;
    if let InlineObject::Image { crop, w, h, .. } = o
        && crop != [0.0; 4]
    {
        let full = |len: f32, lo: f32, hi: f32| len / (1.0 - lo - hi).max(0.05);
        let (w, h) = fit_size(full(w, crop[0], crop[2]), full(h, crop[1], crop[3]), true);
        s.join_next_undo();
        s.run("picture.crop", &json!({ "width": w, "height": h }))?;
    }
    s.join_next_undo();
    let done = s.run(RESET_ONLY, &json!({}))?;
    s.last_command = Some((RESET.into(), json!({})));
    Ok(done)
}
