//! The sums behind the avatar editor (avatar.rs): which square of a turned picture is kept, and
//! where its corners are in the picture as loaded. The server makes the saved picture from the
//! same four numbers (crates/server/src/avatar.rs: quarter turns clockwise, the square's middle
//! as fractions of the turned picture, its side as a fraction of the shorter side).
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the editor is part of the web app only"))]

/// The biggest picture file taken (10 MB), as on the server.
pub const MAX_UPLOAD: usize = 10 * 1024 * 1024;
/// The closest zoom: the square is a quarter of the shorter side.
pub const MAX_ZOOM: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    /// Quarter turns clockwise (0–3).
    pub turns: u8,
    /// The square's middle, as fractions of the turned picture's width and height.
    pub cx: f32,
    pub cy: f32,
    /// 1 = the whole shorter side; up to `MAX_ZOOM`.
    pub zoom: f32,
}

impl Default for Crop {
    fn default() -> Self {
        Crop { turns: 0, cx: 0.5, cy: 0.5, zoom: 1.0 }
    }
}

impl Crop {
    /// The turned picture's width and height, for a picture loaded as `w` × `h`.
    pub fn turned(&self, w: f32, h: f32) -> (f32, f32) {
        if self.turns % 2 == 1 { (h, w) } else { (w, h) }
    }

    /// The square's side as a fraction of the shorter side (what the server is sent as `size`).
    pub fn size(&self) -> f32 {
        1.0 / self.zoom.clamp(1.0, MAX_ZOOM)
    }

    /// Half the square, as fractions of the turned picture's width and height.
    pub fn half(&self, w: f32, h: f32) -> (f32, f32) {
        let (tw, th) = self.turned(w.max(1.0), h.max(1.0));
        let side = self.size() * tw.min(th);
        (side / tw / 2.0, side / th / 2.0)
    }

    /// Keeps the zoom in range and the square inside the picture.
    pub fn tidy(&mut self, w: f32, h: f32) {
        self.turns %= 4;
        self.zoom = self.zoom.clamp(1.0, MAX_ZOOM);
        let (hx, hy) = self.half(w, h);
        self.cx = self.cx.clamp(hx, 1.0 - hx);
        self.cy = self.cy.clamp(hy, 1.0 - hy);
    }

    /// Moves the picture under the square by a drag of (`dx`, `dy`), given as fractions of the
    /// square's side (dragging right shows what is further left).
    pub fn drag(&mut self, dx: f32, dy: f32, w: f32, h: f32) {
        let (hx, hy) = self.half(w, h);
        self.cx -= dx * hx * 2.0;
        self.cy -= dy * hy * 2.0;
        self.tidy(w, h);
    }

    /// A quarter turn (clockwise or not), keeping the same part of the picture in the square.
    pub fn turn(&mut self, clockwise: bool, w: f32, h: f32) {
        let (cx, cy) = (self.cx, self.cy);
        if clockwise {
            (self.cx, self.cy) = (1.0 - cy, cx);
            self.turns = (self.turns + 1) % 4;
        } else {
            (self.cx, self.cy) = (cy, 1.0 - cx);
            self.turns = (self.turns + 3) % 4;
        }
        self.tidy(w, h);
    }

    /// A place in the turned picture (fractions) → the same place in the picture as loaded.
    pub fn unturned(&self, u: f32, v: f32) -> (f32, f32) {
        match self.turns % 4 {
            1 => (v, 1.0 - u),
            2 => (1.0 - u, 1.0 - v),
            3 => (1.0 - v, u),
            _ => (u, v),
        }
    }

    /// The square's corners (top left, top right, bottom right, bottom left, as shown) as
    /// places in the picture as loaded: what to draw in the editor's square.
    pub fn corners(&self, w: f32, h: f32) -> [(f32, f32); 4] {
        let (hx, hy) = self.half(w, h);
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(sx, sy)| self.unturned(self.cx + sx * hx, self.cy + sy * hy))
    }

    /// The request's query (`turns=…&cx=…&cy=…&size=…`).
    pub fn query(&self) -> String {
        format!("turns={}&cx={:.5}&cy={:.5}&size={:.5}", self.turns % 4, self.cx, self.cy, self.size())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5
    }

    #[test]
    fn the_square_starts_as_the_middle_of_the_picture_and_stays_inside() {
        let mut c = Crop::default();
        c.tidy(400.0, 200.0);
        assert_eq!(c.half(400.0, 200.0), (0.25, 0.5));
        let want = [(0.25, 0.0), (0.75, 0.0), (0.75, 1.0), (0.25, 1.0)];
        assert!(c.corners(400.0, 200.0).iter().zip(want).all(|(a, b)| near(*a, b)));
        // Dragging the picture right by a whole square shows its left end, and no further.
        c.drag(1.0, 0.3, 400.0, 200.0);
        assert!(near((c.cx, c.cy), (0.25, 0.5)), "{c:?}");
        c.drag(5.0, 0.0, 400.0, 200.0);
        assert!(near((c.cx, c.cy), (0.25, 0.5)));
        // Zoom is kept in range.
        c.zoom = 99.0;
        c.tidy(400.0, 200.0);
        assert_eq!((c.zoom, c.size()), (MAX_ZOOM, 0.25));
        assert_eq!(c.query(), "turns=0&cx=0.25000&cy=0.50000&size=0.25000");
    }

    /// Every turn, as the server turns pictures (image's rotate90: clockwise): the turned
    /// picture's top-left corner is the loaded picture's bottom left after one turn, and so on.
    #[test]
    fn every_turn_maps_back_to_the_loaded_picture() {
        let top_left = [(0, (0.0, 0.0)), (1, (0.0, 1.0)), (2, (1.0, 1.0)), (3, (1.0, 0.0))];
        let top_right = [(0, (1.0, 0.0)), (1, (0.0, 0.0)), (2, (0.0, 1.0)), (3, (1.0, 1.0))];
        for (turns, want) in top_left {
            assert!(near(Crop { turns, ..Crop::default() }.unturned(0.0, 0.0), want), "{turns}");
        }
        for (turns, want) in top_right {
            assert!(near(Crop { turns, ..Crop::default() }.unturned(1.0, 0.0), want), "{turns}");
        }
    }

    #[test]
    fn turning_keeps_the_same_part_in_the_square() {
        let (w, h) = (400.0, 200.0);
        let mut c = Crop { turns: 0, cx: 0.3, cy: 0.5, zoom: 2.0 };
        c.tidy(w, h);
        let middle = c.unturned(c.cx, c.cy);
        for clockwise in [true, true, true, true, false, false, false, false] {
            c.turn(clockwise, w, h);
            assert!(near(c.unturned(c.cx, c.cy), middle), "{c:?}");
        }
        assert_eq!(c.turns, 0);
        c.turn(false, w, h);
        assert_eq!((c.turns, c.turned(w, h)), (3, (200.0, 400.0)));
    }
}
