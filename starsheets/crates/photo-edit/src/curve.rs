//! Tone curve: one curve for all three channels plus one each for Red, Green and Blue.
//!
//! A curve is a list of points (in, out), both 0..=255, sorted by `in`, the first and last point
//! being the ends of the line. An empty list means "untouched" (the straight line from (0, 0) to
//! (255, 255)). The line through the points is a monotone cubic (Fritsch-Carlson): it passes
//! through every point and never overshoots between two of them, so a lifted mid point brightens
//! the mid tones and leaves pure black and pure white where they are. Before the first point and
//! after the last one the line is flat. The same per-pixel code runs for the editor's preview,
//! thumbnails and Save copy.

use serde::{Deserialize, Serialize};

/// Most points on one curve (ends included).
pub const MAX_POINTS: usize = 16;

/// The four curves, in switch order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    All,
    Red,
    Green,
    Blue,
}

impl Channel {
    pub const ALL: [Channel; 4] = [Channel::All, Channel::Red, Channel::Green, Channel::Blue];

    /// The word on the switch.
    pub fn label(self) -> &'static str {
        match self {
            Channel::All => "All",
            Channel::Red => "Red",
            Channel::Green => "Green",
            Channel::Blue => "Blue",
        }
    }

    /// The dot beside the word (`None` for All).
    pub fn dot(self) -> Option<[u8; 3]> {
        match self {
            Channel::All => None,
            Channel::Red => Some([229, 83, 75]),
            Channel::Green => Some([82, 174, 92]),
            Channel::Blue => Some([74, 140, 232]),
        }
    }
}

/// The four curves. Each list is empty (untouched) or 2..=[`MAX_POINTS`] points with strictly
/// rising `in`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToneCurve {
    pub all: Vec<[u8; 2]>,
    pub red: Vec<[u8; 2]>,
    pub green: Vec<[u8; 2]>,
    pub blue: Vec<[u8; 2]>,
}

/// The straight line, as points.
pub const STRAIGHT: [[u8; 2]; 2] = [[0, 0], [255, 255]];

impl ToneCurve {
    pub fn points(&self, c: Channel) -> &Vec<[u8; 2]> {
        match c {
            Channel::All => &self.all,
            Channel::Red => &self.red,
            Channel::Green => &self.green,
            Channel::Blue => &self.blue,
        }
    }

    pub fn points_mut(&mut self, c: Channel) -> &mut Vec<[u8; 2]> {
        match c {
            Channel::All => &mut self.all,
            Channel::Red => &mut self.red,
            Channel::Green => &mut self.green,
            Channel::Blue => &mut self.blue,
        }
    }

    /// The points to draw for a channel: its own, or the two ends of the straight line.
    pub fn shown(&self, c: Channel) -> Vec<[u8; 2]> {
        let p = self.points(c);
        if p.is_empty() { STRAIGHT.to_vec() } else { p.clone() }
    }

    /// Store points for a channel, dropping them when they are the bare straight line again (the
    /// two end points only). A point added ON the line is kept: it is the point the user just
    /// clicked and is about to drag (dropping it left the selection on the end point).
    pub fn set(&mut self, c: Channel, pts: Vec<[u8; 2]>) {
        *self.points_mut(c) = if pts.is_empty() || pts == STRAIGHT { Vec::new() } else { pts };
    }

    pub fn channel_is_identity(&self, c: Channel) -> bool {
        channel_is_straight(self.points(c))
    }

    pub fn is_identity(&self) -> bool {
        Channel::ALL.iter().all(|c| self.channel_is_identity(*c))
    }

    /// Checks the shape rules (count, order). Used by validation and sanitising.
    pub fn check(&self) -> Result<(), crate::EditError> {
        for c in Channel::ALL {
            let p = self.points(c);
            if p.len() == 1 || p.len() > MAX_POINTS {
                return Err(crate::EditError(format!("curve.{} needs 2..={MAX_POINTS} points", c.label().to_lowercase())));
            }
            if p.windows(2).any(|w| w[0][0] >= w[1][0]) {
                return Err(crate::EditError(format!("curve.{} points must rise left to right", c.label().to_lowercase())));
            }
        }
        Ok(())
    }

    /// The same curves with any broken list replaced by the straight line.
    pub fn sanitized(&self) -> ToneCurve {
        let fix = |p: &Vec<[u8; 2]>| {
            if p.len() < 2 || p.len() > MAX_POINTS || p.windows(2).any(|w| w[0][0] >= w[1][0]) { Vec::new() } else { p.clone() }
        };
        ToneCurve { all: fix(&self.all), red: fix(&self.red), green: fix(&self.green), blue: fix(&self.blue) }
    }
}

fn channel_is_straight(p: &[[u8; 2]]) -> bool {
    p.is_empty() || (p.iter().all(|q| q[0] == q[1]) && p.first() == Some(&[0, 0]) && p.last() == Some(&[255, 255]))
}

/// The line through `pts` (0..=255 each) at `x` (0..=1), out 0..=1.
pub fn eval(pts: &[[u8; 2]], x: f32) -> f32 {
    if pts.len() < 2 {
        return x;
    }
    let xs: Vec<f32> = pts.iter().map(|p| p[0] as f32 / 255.0).collect();
    let ys: Vec<f32> = pts.iter().map(|p| p[1] as f32 / 255.0).collect();
    let m = tangents(&xs, &ys);
    hermite(&xs, &ys, &m, x)
}

/// Fritsch-Carlson tangents: no overshoot between points.
fn tangents(xs: &[f32], ys: &[f32]) -> Vec<f32> {
    let n = xs.len();
    let d: Vec<f32> = (0..n - 1).map(|i| (ys[i + 1] - ys[i]) / (xs[i + 1] - xs[i])).collect();
    let mut m = vec![0.0; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..n - 1 {
        m[i] = if d[i - 1] * d[i] <= 0.0 { 0.0 } else { (d[i - 1] + d[i]) / 2.0 };
    }
    for i in 0..n - 1 {
        if d[i] == 0.0 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
            continue;
        }
        let (a, b) = (m[i] / d[i], m[i + 1] / d[i]);
        let s = a * a + b * b;
        if s > 9.0 {
            let t = 3.0 / s.sqrt();
            m[i] = t * a * d[i];
            m[i + 1] = t * b * d[i];
        }
    }
    m
}

fn hermite(xs: &[f32], ys: &[f32], m: &[f32], x: f32) -> f32 {
    let n = xs.len();
    if x <= xs[0] {
        return ys[0];
    }
    if x >= xs[n - 1] {
        return ys[n - 1];
    }
    let i = xs.windows(2).position(|w| x < w[1]).unwrap_or(n - 2);
    let h = xs[i + 1] - xs[i];
    let t = (x - xs[i]) / h;
    let (t2, t3) = (t * t, t * t * t);
    let v = (2.0 * t3 - 3.0 * t2 + 1.0) * ys[i] + (t3 - 2.0 * t2 + t) * h * m[i] + (-2.0 * t3 + 3.0 * t2) * ys[i + 1] + (t3 - t2) * h * m[i + 1];
    v.clamp(0.0, 1.0)
}

/// Lookup table size: 1024 steps, read with straight-line blending between steps.
const LUT: usize = 1024;

/// The four curves as tables, built once per render.
pub(crate) struct Luts {
    all: Option<Vec<f32>>,
    rgb: [Option<Vec<f32>>; 3],
}

fn table(pts: &[[u8; 2]]) -> Option<Vec<f32>> {
    (!channel_is_straight(pts)).then(|| (0..=LUT).map(|i| eval(pts, i as f32 / LUT as f32)).collect())
}

fn read(t: &[f32], v: f32) -> f32 {
    let p = v.clamp(0.0, 1.0) * LUT as f32;
    let i = (p as usize).min(LUT - 1);
    let f = p - i as f32;
    t[i] + (t[i + 1] - t[i]) * f
}

impl Luts {
    pub(crate) fn new(c: &ToneCurve) -> Option<Luts> {
        (!c.is_identity()).then(|| Luts { all: table(&c.all), rgb: [table(&c.red), table(&c.green), table(&c.blue)] })
    }

    pub(crate) fn apply(&self, r: f32, g: f32, b: f32) -> (f32, f32, f32) {
        let mut v = [r, g, b];
        for (i, x) in v.iter_mut().enumerate() {
            if let Some(t) = &self.all {
                *x = read(t, *x);
            }
            if let Some(t) = &self.rgb[i] {
                *x = read(t, *x);
            }
        }
        (v[0], v[1], v[2])
    }
}

/// Stored shape: `{"all": [[0,0],[64,82],[255,255]], ...}`, untouched curves left out.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawCurve {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    all: Vec<[i64; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    red: Vec<[i64; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    green: Vec<[i64; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    blue: Vec<[i64; 2]>,
}

pub(crate) fn from_raw(raw: Option<RawCurve>) -> Result<ToneCurve, crate::EditError> {
    let Some(r) = raw else { return Ok(ToneCurve::default()) };
    let conv = |name: &str, v: &[[i64; 2]]| -> Result<Vec<[u8; 2]>, crate::EditError> {
        if v.len() > MAX_POINTS {
            return Err(crate::EditError(format!("curve.{name} has more than {MAX_POINTS} points")));
        }
        v.iter()
            .map(|p| match (u8::try_from(p[0]), u8::try_from(p[1])) {
                (Ok(a), Ok(b)) => Ok([a, b]),
                _ => Err(crate::EditError(format!("curve.{name} points must be 0..=255"))),
            })
            .collect()
    };
    let mut c = ToneCurve::default();
    for (ch, v) in [(Channel::All, &r.all), (Channel::Red, &r.red), (Channel::Green, &r.green), (Channel::Blue, &r.blue)] {
        let pts = conv(&ch.label().to_lowercase(), v)?;
        c.set(ch, pts);
    }
    c.check()?;
    Ok(c)
}

pub(crate) fn to_raw(c: &ToneCurve) -> Option<RawCurve> {
    if c.is_identity() {
        return None;
    }
    let w = |p: &Vec<[u8; 2]>| p.iter().map(|q| [q[0] as i64, q[1] as i64]).collect();
    Some(RawCurve { all: w(&c.all), red: w(&c.red), green: w(&c.green), blue: w(&c.blue) })
}
