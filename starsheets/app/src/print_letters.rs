//! Card 671: a letter none of our fonts has (Chinese, a rare sign), for a PDF: the browser draws it,
//! as it does for the screen (eframe's `canvas_glyphs`), only larger, so that it is sharp on paper.

use std::cell::RefCell;
use std::collections::HashMap;

use gridcraft_engine::cmd::print::pdf::{DrawLetter, LetterPicture};
use wasm_bindgen::JsCast as _;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

/// Room for soft edges around the letter.
const PADDING: f64 = 2.0;
/// The same fonts as on the screen, which has no bold or italic of them either.
const FONT: &str = "system-ui, sans-serif, \"Apple Color Emoji\", \"Segoe UI Emoji\", \"Noto Color Emoji\"";
/// No font has it: what the browser shows for it is what it shows for a letter it doesn't have.
const NO_LETTER: &str = "\u{0378}";
/// Most pixels a picture is wide or high. A longer cluster is drawn with a smaller em.
const LARGEST: f64 = 2048.0;

struct Canvas {
    canvas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
    /// What the browser shows for a letter it doesn't have, by the pixels an em is high.
    empty_box: HashMap<u16, Option<LetterPicture>>,
}

thread_local!(static CANVAS: RefCell<Option<Canvas>> = const { RefCell::new(None) });

pub fn drawer() -> DrawLetter {
    std::sync::Arc::new(|letter, em| {
        CANVAS.with_borrow_mut(|slot| {
            if slot.is_none() {
                *slot = Canvas::new();
            }
            slot.as_mut()?.letter(letter, em)
        })
    })
}

impl Canvas {
    fn new() -> Option<Canvas> {
        let canvas: HtmlCanvasElement = web_sys::window()?.document()?.create_element("canvas").ok()?.dyn_into().ok()?;
        // Every drawing is read back at once: without this the browser may keep it on the graphics card.
        let read = js_sys::Object::new();
        js_sys::Reflect::set(&read, &"willReadFrequently".into(), &true.into()).ok()?;
        let context: CanvasRenderingContext2d = canvas.get_context_with_context_options("2d", &read).ok()??.dyn_into().ok()?;
        Some(Canvas { canvas, context, empty_box: HashMap::new() })
    }

    fn letter(&mut self, letter: &str, em: f32) -> Option<LetterPicture> {
        if letter.trim().is_empty() {
            return None;
        }
        let key = em as u16;
        if !self.empty_box.contains_key(&key) {
            let empty_box = self.draw(NO_LETTER, "white", em);
            self.empty_box.insert(key, empty_box);
        }
        let white = self.draw(letter, "white", em)?;
        if self.empty_box.get(&key).and_then(Option::as_ref) == Some(&white) {
            return None;
        }
        // A letter takes the colour it is drawn in, an emoji keeps its own.
        let black = self.draw(letter, "black", em)?;
        let (mut takes, mut keeps) = (0_usize, 0_usize);
        for (w, b) in white.rgba.as_chunks::<4>().0.iter().zip(black.rgba.as_chunks::<4>().0) {
            if w[3] == 255 && b[3] == 255 {
                let same = w.iter().zip(b).take(3).all(|(w, b)| w.abs_diff(*b) < 128);
                if same { keeps += 1 } else { takes += 1 }
            }
        }
        Some(LetterPicture { colour: keeps > takes, ..white })
    }

    fn draw(&self, letter: &str, colour: &str, em: f32) -> Option<LetterPicture> {
        let c = &self.context;
        let measure = |em: f64| {
            c.set_font(&format!("{em}px {FONT}"));
            c.set_text_baseline("alphabetic");
            c.measure_text(letter).ok()
        };
        let mut em = f64::from(em);
        let mut m = measure(em)?;
        let side =
            (m.actual_bounding_box_left() + m.actual_bounding_box_right()).max(m.actual_bounding_box_ascent() + m.actual_bounding_box_descent());
        if side + 2.0 * PADDING + 1.0 > LARGEST {
            em = (em * (LARGEST - 2.0 * PADDING - 2.0) / side).floor().max(1.0);
            m = measure(em)?;
        }
        let (left, ascent) = (m.actual_bounding_box_left(), m.actual_bounding_box_ascent());
        let width = (left + m.actual_bounding_box_right() + 2.0 * PADDING).ceil().max(1.0) as u32;
        let height = (ascent + m.actual_bounding_box_descent() + 2.0 * PADDING).ceil().max(1.0) as u32;
        if f64::from(width) > LARGEST || f64::from(height) > LARGEST {
            return None;
        }
        // Setting a size clears the canvas and everything set on it.
        self.canvas.set_width(width);
        self.canvas.set_height(height);
        c.set_font(&format!("{em}px {FONT}"));
        c.set_text_baseline("alphabetic");
        c.set_fill_style_str(colour);
        c.fill_text(letter, PADDING + left, PADDING + ascent).ok()?;
        let rgba = c.get_image_data(0.0, 0.0, f64::from(width), f64::from(height)).ok()?.data().0;
        Some(LetterPicture {
            width,
            height,
            rgba,
            colour: false,
            em: em as f32,
            left: -(left + PADDING) as f32,
            top: (ascent + PADDING) as f32,
            advance: m.width() as f32,
        })
    }
}
