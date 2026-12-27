//! Card 671: a letter none of our fonts has (Chinese, a rare sign), for a PDF: the browser draws it,
//! as it does for the screen (eframe's `canvas_glyphs`), only larger, so that it is sharp on paper.

use std::cell::RefCell;

use gridcraft_engine::cmd::print::pdf::{DrawLetter, LetterPicture};
use wasm_bindgen::JsCast as _;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

/// Pixels an em is high: at 11 points, 1,675 to the inch.
const EM: f64 = 256.0;
/// Room for soft edges around the letter.
const PADDING: f64 = 2.0;
/// The same fonts as on the screen.
const FONT: &str = "256px system-ui, sans-serif, \"Apple Color Emoji\", \"Segoe UI Emoji\", \"Noto Color Emoji\"";
/// No font has it: what the browser shows for it is what it shows for a letter it doesn't have.
const NO_LETTER: &str = "\u{0378}";
/// A cluster can be long; a picture of it isn't worth more.
const LARGEST: u32 = 2048;

struct Canvas {
    canvas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
    empty_box: Option<LetterPicture>,
}

thread_local!(static CANVAS: RefCell<Option<Canvas>> = const { RefCell::new(None) });

pub fn drawer() -> DrawLetter {
    std::sync::Arc::new(|letter| {
        CANVAS.with_borrow_mut(|slot| {
            if slot.is_none() {
                *slot = Canvas::new();
            }
            slot.as_ref()?.letter(letter)
        })
    })
}

impl Canvas {
    fn new() -> Option<Canvas> {
        let canvas: HtmlCanvasElement = web_sys::window()?.document()?.create_element("canvas").ok()?.dyn_into().ok()?;
        let context: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
        let mut new = Canvas { canvas, context, empty_box: None };
        new.empty_box = new.draw(NO_LETTER, "white");
        Some(new)
    }

    fn letter(&self, letter: &str) -> Option<LetterPicture> {
        if letter.trim().is_empty() {
            return None;
        }
        let white = self.draw(letter, "white")?;
        if self.empty_box.as_ref() == Some(&white) {
            return None;
        }
        // A letter takes the colour it is drawn in, an emoji keeps its own.
        let black = self.draw(letter, "black")?;
        let (mut takes, mut keeps) = (0_usize, 0_usize);
        for (w, b) in white.rgba.as_chunks::<4>().0.iter().zip(black.rgba.as_chunks::<4>().0) {
            if w[3] == 255 && b[3] == 255 {
                let same = w.iter().zip(b).take(3).all(|(w, b)| w.abs_diff(*b) < 128);
                if same { keeps += 1 } else { takes += 1 }
            }
        }
        Some(LetterPicture { colour: keeps > takes, ..white })
    }

    fn draw(&self, letter: &str, colour: &str) -> Option<LetterPicture> {
        let c = &self.context;
        c.set_font(FONT);
        c.set_text_baseline("alphabetic");
        let m = c.measure_text(letter).ok()?;
        let (left, ascent) = (m.actual_bounding_box_left(), m.actual_bounding_box_ascent());
        let width = (left + m.actual_bounding_box_right() + 2.0 * PADDING).ceil().max(1.0) as u32;
        let height = (ascent + m.actual_bounding_box_descent() + 2.0 * PADDING).ceil().max(1.0) as u32;
        if width > LARGEST || height > LARGEST {
            return None;
        }
        // Setting a size clears the canvas and everything set on it.
        self.canvas.set_width(width);
        self.canvas.set_height(height);
        c.set_font(FONT);
        c.set_text_baseline("alphabetic");
        c.set_fill_style_str(colour);
        c.fill_text(letter, PADDING + left, PADDING + ascent).ok()?;
        let rgba = c.get_image_data(0.0, 0.0, f64::from(width), f64::from(height)).ok()?.data().0;
        Some(LetterPicture {
            width,
            height,
            rgba,
            colour: false,
            em: EM as f32,
            left: -(left + PADDING) as f32,
            top: (ascent + PADDING) as f32,
            advance: m.width() as f32,
        })
    }
}
