//! Colour mix: Hue, Saturation and Brightness for eight colour ranges (the bands Lightroom's
//! HSL panel uses: red, orange, yellow, green, aqua, blue, purple, magenta).
//!
//! Each band has a centre hue. A pixel between two neighbouring centres takes a smooth blend of
//! those two bands' settings and nothing from the other six, so changing Blue never moves a green
//! or a skin tone. Greys (little colour) are left alone. The same per-pixel code runs for the
//! editor's preview, thumbnails and Save copy, so all three agree.

use serde::{Deserialize, Serialize};

/// One band: key (as stored), the word shown, its centre hue in degrees and the swatch colour.
pub struct Band {
    pub key: &'static str,
    pub label: &'static str,
    pub centre: f32,
    pub swatch: [u8; 3],
}

/// The eight bands in rail order (hue order, red first). Aqua and blue sit a little lower than a
/// plain colour wheel would put them, so an everyday blue sky (hue ~195-220) is "Blue", as in
/// Lightroom, and skin tones (hue ~15-35) are "Orange".
pub const BANDS: [Band; 8] = [
    Band { key: "red", label: "Red", centre: 0.0, swatch: [229, 83, 75] },
    Band { key: "orange", label: "Orange", centre: 30.0, swatch: [240, 138, 64] },
    Band { key: "yellow", label: "Yellow", centre: 60.0, swatch: [230, 196, 64] },
    Band { key: "green", label: "Green", centre: 120.0, swatch: [82, 174, 92] },
    Band { key: "aqua", label: "Aqua", centre: 165.0, swatch: [60, 196, 206] },
    Band { key: "blue", label: "Blue", centre: 210.0, swatch: [74, 140, 232] },
    Band { key: "purple", label: "Purple", centre: 270.0, swatch: [146, 104, 222] },
    Band { key: "magenta", label: "Magenta", centre: 320.0, swatch: [216, 92, 180] },
];

/// Largest hue turn (degrees) at Hue ±100.
const MAX_TURN: f32 = 30.0;
/// Chroma under which a pixel counts as grey and is left alone (it fades in up to this).
const GREY: f32 = 0.12;

/// One band's settings, each -100..=100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MixBand {
    pub hue: i32,
    pub saturation: i32,
    pub brightness: i32,
}

impl MixBand {
    pub fn is_zero(&self) -> bool {
        self.hue == 0 && self.saturation == 0 && self.brightness == 0
    }
}

/// The eight bands' settings, in [`BANDS`] order. `ColourMix::default()` changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ColourMix(pub [MixBand; 8]);

impl ColourMix {
    pub fn is_identity(&self) -> bool {
        self.0.iter().all(MixBand::is_zero)
    }

    /// Band index by its key ("blue").
    pub fn index(key: &str) -> Option<usize> {
        BANDS.iter().position(|b| b.key == key)
    }
}

/// Hue (degrees, 0..360) and chroma (0..1) of an sRGB colour (0..1 each).
fn hue_chroma(r: f32, g: f32, b: f32) -> (f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let c = max - min;
    if c <= 0.0 {
        return (0.0, 0.0);
    }
    let h = if max == r {
        ((g - b) / c).rem_euclid(6.0)
    } else if max == g {
        (b - r) / c + 2.0
    } else {
        (r - g) / c + 4.0
    };
    (h * 60.0, c)
}

/// The band nearest in hue to this colour (what "Pick from photo" chooses).
pub fn nearest_band(rgb: [u8; 3]) -> usize {
    let (h, _) = hue_chroma(rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0);
    let dist = |c: f32| {
        let d = (h - c).abs();
        d.min(360.0 - d)
    };
    (0..BANDS.len()).min_by(|&a, &b| dist(BANDS[a].centre).total_cmp(&dist(BANDS[b].centre))).unwrap_or(0)
}

/// The two bands a hue lies between and the share of the second (smoothed, 0..1).
fn neighbours(h: f32) -> (usize, usize, f32) {
    let n = BANDS.len();
    for (i, band) in BANDS.iter().enumerate() {
        let j = (i + 1) % n;
        let (a, mut b) = (band.centre, BANDS[j].centre);
        if b <= a {
            b += 360.0;
        }
        let hh = if h < a { h + 360.0 } else { h };
        if hh >= a && hh < b {
            let t = (hh - a) / (b - a);
            return (i, j, t * t * (3.0 - 2.0 * t));
        }
    }
    (0, 0, 0.0)
}

/// sRGB (0..1) from hue (degrees), chroma and the largest channel.
fn from_hue(h: f32, c: f32, max: f32) -> (f32, f32, f32) {
    let hp = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (hp.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = max - c;
    (r + m, g + m, b + m)
}

/// Applies the mix to one pixel (sRGB, each 0..1).
pub(crate) fn apply_px(m: &ColourMix, r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let (h, c) = hue_chroma(r, g, b);
    if c < 1e-4 {
        return (r, g, b);
    }
    let (i, j, t) = neighbours(h);
    let (bi, bj) = (m.0[i], m.0[j]);
    if bi.is_zero() && bj.is_zero() {
        return (r, g, b);
    }
    let x = (c / GREY).min(1.0);
    let strength = x * x * (3.0 - 2.0 * x);
    let mix = |a: i32, b: i32| ((a as f32) * (1.0 - t) + (b as f32) * t) / 100.0 * strength;
    let (dh, ds, dl) = (mix(bi.hue, bj.hue), mix(bi.saturation, bj.saturation), mix(bi.brightness, bj.brightness));
    let (mut r, mut g, mut b) = (r, g, b);
    if dh != 0.0 {
        (r, g, b) = from_hue(h + dh * MAX_TURN, c, r.max(g).max(b));
    }
    if ds != 0.0 {
        let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let k = (1.0 + ds).max(0.0);
        (r, g, b) = (y + (r - y) * k, y + (g - y) * k, y + (b - y) * k);
    }
    if dl != 0.0 {
        let k = 1.0 + 0.5 * dl;
        (r, g, b) = (r * k, g * k, b * k);
    }
    (r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0))
}

// ---- wire shape: {"blue": {"hue": -8, "saturation": 30, "brightness": -10}}, zero bands left out ----

#[derive(Serialize, Deserialize, Default, Clone, Copy)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct RawBand {
    #[serde(skip_serializing_if = "Option::is_none")]
    hue: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    saturation: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    brightness: Option<i64>,
}

/// Map from band key to its settings; an unknown band name is refused.
pub(crate) type RawMix = std::collections::BTreeMap<String, RawBand>;

pub(crate) fn from_raw(raw: Option<RawMix>) -> Result<ColourMix, crate::EditError> {
    let mut m = ColourMix::default();
    let Some(raw) = raw else { return Ok(m) };
    let s = |name: &str, v: Option<i64>| match v {
        None => Ok(0),
        Some(v) if (-100..=100).contains(&v) => Ok(v as i32),
        Some(_) => Err(crate::EditError(format!("mix.{name} must be -100..=100"))),
    };
    for (k, b) in raw {
        let i = ColourMix::index(&k).ok_or_else(|| crate::EditError(format!("mix: unknown colour {k:?}")))?;
        m.0[i] = MixBand { hue: s(&k, b.hue)?, saturation: s(&k, b.saturation)?, brightness: s(&k, b.brightness)? };
    }
    Ok(m)
}

pub(crate) fn to_raw(m: &ColourMix) -> Option<RawMix> {
    if m.is_identity() {
        return None;
    }
    let nz = |v: i32| (v != 0).then_some(v as i64);
    Some(
        BANDS
            .iter()
            .zip(m.0)
            .filter(|(_, b)| !b.is_zero())
            .map(|(band, b)| (band.key.to_string(), RawBand { hue: nz(b.hue), saturation: nz(b.saturation), brightness: nz(b.brightness) }))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(m: &ColourMix, rgb: [u8; 3]) -> [u8; 3] {
        let f = |v: u8| v as f32 / 255.0;
        let (r, g, b) = apply_px(m, f(rgb[0]), f(rgb[1]), f(rgb[2]));
        [r, g, b].map(|v| (v * 255.0).round() as u8)
    }

    #[test]
    fn picks_blue_for_sky_and_orange_for_skin() {
        for sky in [[135, 206, 235], [88, 140, 200], [100, 150, 220], [70, 130, 180]] {
            assert_eq!(BANDS[nearest_band(sky)].key, "blue", "sky {sky:?}");
        }
        for skin in [[224, 172, 140], [141, 85, 36], [255, 219, 172], [198, 134, 66]] {
            assert_eq!(BANDS[nearest_band(skin)].key, "orange", "skin {skin:?}");
        }
        assert_eq!(BANDS[nearest_band([40, 160, 60])].key, "green");
        assert_eq!(BANDS[nearest_band([220, 30, 40])].key, "red");
    }

    #[test]
    fn blue_change_leaves_other_ranges_untouched() {
        let mut m = ColourMix::default();
        m.0[5] = MixBand { hue: -60, saturation: 80, brightness: -50 };
        assert_ne!(px(&m, [88, 140, 200]), [88, 140, 200], "sky changes");
        for other in [[220, 30, 40], [224, 172, 140], [230, 200, 60], [40, 160, 60], [150, 80, 200], [210, 60, 170], [128, 128, 128], [250, 250, 250]]
        {
            assert_eq!(px(&m, other), other, "{other:?} must not move");
        }
    }

    #[test]
    fn zero_mix_and_greys_are_exact() {
        let m = ColourMix::default();
        assert_eq!(px(&m, [12, 200, 99]), [12, 200, 99]);
        let mut all = ColourMix::default();
        all.0.fill(MixBand { hue: 100, saturation: 100, brightness: 100 });
        assert_eq!(px(&all, [90, 90, 90]), [90, 90, 90]);
    }

    #[test]
    fn falloff_is_smooth_between_neighbours() {
        let mut m = ColourMix::default();
        m.0[5].saturation = -100;
        // Walk hue from aqua's centre to blue's: the effect grows without a jump.
        let mut last = 0.0f32;
        for step in 0..=45 {
            let h = 165.0 + step as f32;
            let (r, g, b) = from_hue(h, 0.6, 0.9);
            let (r2, g2, b2) = apply_px(&m, r, g, b);
            // How much of the colour's chroma was taken away (the band's share at this hue).
            let moved = 1.0 - hue_chroma(r2, g2, b2).1 / hue_chroma(r, g, b).1;
            assert!(moved + 1e-4 >= last, "monotonic at {h}");
            assert!(moved - last < 0.12, "no jump at {h}");
            last = moved;
        }
    }
}
