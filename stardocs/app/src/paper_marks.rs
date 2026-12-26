//! Card 638: commented text and a selection on a page colour of one's own. Both have fixed colours made
//! for white and the usual dark paper; on another paper those can be all but the paper's own colour.
//! [`on`] works out from the paper what to use there. White and the usual dark page never come here.

use egui::{Color32, Stroke};
use wordcraft_doc::Rgb;
use wordcraft_render::{PageLook, RenderOptions, contrast};
use wordcraft_ui_egui::theme::Tokens;

use crate::looks::{HIGHLIGHT, HIGHLIGHT_ACTIVE};

/// The colours for one paper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Marks {
    pub paper: Rgb,
    /// Behind commented text, and behind that of the comment in use, as the engine is given them (it
    /// darkens them on a dark page).
    pub comments: [Color32; 2],
    /// Laid over selected text, and the line round it (none where the first is seen by itself).
    pub selection: (Color32, Stroke),
}

pub(crate) fn on(paper: Rgb) -> Marks {
    Marks { paper, comments: [HIGHLIGHT, HIGHLIGHT_ACTIVE], selection: (Tokens::dark().selection, Stroke::NONE) }
}

/// The least contrast text is given on a page (WCAG AA), as in the engine.
const READABLE: f32 = 4.5;

/// What `over` looks like laid over `under`, as the screen mixes them.
fn covered(under: Rgb, over: Color32) -> Rgb {
    let left = 255 - u32::from(over.a());
    let mix = |u: u8, o: u8| (u32::from(o) + (u32::from(u) * left + 127) / 255).min(255) as u8;
    Rgb(mix(under.0, over.r()), mix(under.1, over.g()), mix(under.2, over.b()))
}

/// How far apart two colours look, hue included: 0 = the same, 1 = black and white (the distance in OKLab).
fn apart(a: Rgb, b: Rgb) -> f32 {
    let lab = |c: Rgb| {
        let [r, g, b] = [c.0, c.1, c.2].map(egui::ecolor::linear_f32_from_gamma_u8);
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        [
            0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        ]
    };
    let (a, b) = (lab(a), lab(b));
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
}

/// How a fill given to the engine comes out on a page of `paper`.
fn drawn(paper: Rgb) -> impl Fn(Color32) -> Rgb {
    let dark = starbase_design::page_dark::is_dark([paper.0, paper.1, paper.2]);
    let mut page = RenderOptions::default();
    page.set_page(if dark { PageLook::Dark(paper) } else { PageLook::Light(paper) });
    move |c| page.ink_fill(Rgb(c.r(), c.g(), c.b()))
}

/// The colour ordinary text has on `paper`.
fn letters(paper: Rgb) -> Rgb {
    if starbase_design::page_dark::is_dark([paper.0, paper.1, paper.2]) { Rgb::WHITE } else { Rgb::BLACK }
}

#[cfg(test)]
#[path = "paper_marks_tests.rs"]
mod tests;
