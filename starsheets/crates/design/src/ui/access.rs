//! Who has access, drawn the same everywhere (card 236): a stack of round letter avatars with
//! "+N" after the first few, and the two link tags ("Signed-in link" outlined, "Public link" in
//! the warning colour). Painted, so a list row can draw them inside its own clickable rect.

use super::{Look, rgb};
use egui::{Align2, Color32, FontId, Painter, Rect, Stroke, pos2, vec2};

/// The warning colour pair (fill, text) for the public-link tag, light or dark by `look`; the
/// text passes 4.5:1 on the fill in both.
pub fn warn_colours(look: &Look) -> (Color32, Color32) {
    let dark = look.card.r() < 128;
    if dark {
        (Color32::from_rgb(0x4A, 0x3B, 0x10), Color32::from_rgb(0xF6, 0xD7, 0x7A))
    } else {
        (Color32::from_rgb(0xFB, 0xEF, 0xC5), Color32::from_rgb(0x6B, 0x46, 0x00))
    }
}

/// Up to `max` avatars for `names` (overlapping a little), then a "+N" circle for the rest,
/// left-centred on `at`. Returns the width drawn.
pub fn avatar_stack(p: &Painter, look: &Look, at: egui::Pos2, names: &[String], max: usize, size: f32) -> f32 {
    let step = size - 6.0;
    let shown = if names.len() > max { max } else { names.len() };
    let mut x = at.x + size / 2.0;
    for n in &names[..shown] {
        let c = pos2(x, at.y);
        p.circle(c, size / 2.0, rgb(crate::people::fill("", n)), Stroke::new(1.5, look.card));
        p.text(c, Align2::CENTER_CENTER, crate::people::initial(n), FontId::proportional(size * 0.5), rgb(crate::people::INITIALS));
        x += step;
    }
    if names.len() > shown {
        let c = pos2(x, at.y);
        p.circle(c, size / 2.0, look.card, Stroke::new(1.0, look.dim));
        p.text(c, Align2::CENTER_CENTER, format!("+{}", names.len() - shown), FontId::proportional(size * 0.45), look.text);
        x += step;
    }
    if names.is_empty() { 0.0 } else { x - at.x - step + size / 2.0 }
}

/// A link tag left-centred on `at`: "Signed-in link" (outlined) or "Public link" (warning
/// colour). Returns its rect.
pub fn access_tag(p: &Painter, look: &Look, at: egui::Pos2, public: bool) -> Rect {
    let label = if public { "Public link" } else { "Signed-in link" };
    let g = p.layout_no_wrap(label.to_string(), FontId::proportional(12.0), look.text);
    let r = Rect::from_min_size(pos2(at.x, at.y - 11.0), vec2(g.size().x + 20.0, 22.0));
    if public {
        let (fill, ink) = warn_colours(look);
        p.rect_filled(r, 11, fill);
        p.text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(12.0), ink);
    } else {
        p.rect_stroke(r, 11, Stroke::new(1.0, look.dim), egui::StrokeKind::Inside);
        p.galley(pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0), g, look.text);
    }
    r
}

/// The people part of a Who cell, never cut with "…": every name ("Ann, Bob and Cy"), or the
/// first two and a count ("Ann, Bob and 10 more"), or just "12 people", whichever fits `room`.
/// One person also shows the role: "Lucy (can view)".
pub fn names_line(p: &Painter, names: &[String], one_role: Option<&str>, room: f32) -> String {
    let fits = |t: &str| p.layout_no_wrap(t.to_string(), FontId::proportional(13.0), Color32::WHITE).size().x <= room;
    let and = |v: &[String]| match v {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    let n = names.len();
    let tries = match n {
        0 => return String::new(),
        1 => vec![one_role.map_or(names[0].clone(), |r| format!("{} ({r})", names[0])), names[0].clone()],
        _ => {
            let mut t = vec![and(names)];
            if n > 3 {
                t.push(format!("{}, {} and {} more", names[0], names[1], n - 2));
            }
            t.push(format!("{n} people"));
            t
        }
    };
    let last = tries.last().cloned().unwrap_or_default();
    tries.into_iter().find(|t| fits(t)).unwrap_or(last)
}
