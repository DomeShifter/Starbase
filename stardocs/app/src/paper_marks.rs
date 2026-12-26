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
    Marks { paper, comments: comments(paper), selection: selection(paper) }
}

/// The two fills nearest to the usual ones that are as far from the paper, and from each other, as
/// the usual one for commented text is from white, with ordinary text readable on both.
fn comments(paper: Rgb) -> [Color32; 2] {
    // From pale yellow over the usual stronger one to a dark orange, in eighths.
    let tones: [Color32; 4] = [HIGHLIGHT, HIGHLIGHT_ACTIVE, Color32::from_rgb(0xF0, 0x93, 0x00), Color32::from_rgb(0xC0, 0x5A, 0x00)];
    let tone = |k: usize| if k == 24 { tones[3] } else { tones[k / 8].lerp_to_gamma(tones[k / 8 + 1], (k % 8) as f32 / 8.0) };
    let rgb = |c: Color32| Rgb(c.r(), c.g(), c.b());
    let least = apart(rgb(HIGHLIGHT), Rgb::WHITE);
    let (drawn, letters) = (drawn(paper), letters(paper));
    let good: Vec<(usize, Rgb)> =
        (0..=24).map(|k| (k, drawn(tone(k)))).filter(|(_, c)| apart(*c, paper) >= least && contrast(letters, *c) >= READABLE).collect();
    let pairs = good.iter().flat_map(|a| good.iter().map(move |b| (*a, *b)));
    let far = pairs.filter(|((_, a), (_, b))| apart(*a, *b) >= least);
    // The comment in use has the stronger tone wherever there is one.
    let best = far.min_by_key(|((a, _), (b, _))| (b < a, a + b.abs_diff(8)));
    best.map_or([HIGHLIGHT, HIGHLIGHT_ACTIVE], |((a, _), (b, _))| [tone(a), tone(b)])
}

/// The usual blue, stronger where needed, else as little white or black as it takes, so that a selection differs from
/// the paper as much as it does on white and its text stays readable. A paper on which text is only just readable
/// leaves no room for that: there it is as strong as the text allows, with a line round it.
fn selection(paper: Rgb) -> (Color32, Stroke) {
    let usual = Tokens::dark().selection;
    let letters = letters(paper);
    let seen = |c: Color32| contrast(covered(paper, c), paper);
    let reads = |c: &Color32| contrast(covered(letters, *c), covered(paper, *c)) >= READABLE;
    let least = contrast(covered(Rgb::WHITE, usual), Rgb::WHITE);
    let [r, g, b, _] = usual.to_srgba_unmultiplied();
    let blue = (usual.a() + 1..=MOST).map(|a| Color32::from_rgba_unmultiplied(r, g, b, a));
    let grey = (1..=MOST).map(Color32::from_white_alpha).chain((1..=MOST).map(Color32::from_black_alpha));
    let all: Vec<Color32> = std::iter::once(usual).chain(blue).chain(grey).filter(reads).collect();
    if let Some(c) = all.iter().find(|c| seen(**c) >= least) {
        return (*c, Stroke::NONE);
    }
    let strongest = all.into_iter().max_by(|a, b| seen(*a).total_cmp(&seen(*b)));
    (strongest.unwrap_or(Color32::TRANSPARENT), Stroke::new(1.0, Color32::from_rgb(letters.0, letters.1, letters.2)))
}

/// The most of the page a selection covers.
const MOST: u8 = 0xC0;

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
