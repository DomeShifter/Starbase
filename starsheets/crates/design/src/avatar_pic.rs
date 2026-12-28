//! Card 326: people's own pictures (avatars) for the apps that have no picture code of their own
//! (Docs, Slides). The header's account button draws `Me::picture`; this loads it the same way in
//! every app: one absolute `/api/avatar/<username>` call (a page under /docs/ or /slides/ would get
//! the HTML fallback from a relative one), decoded by the browser, kept as a texture per person.
//!
//! The picture is asked for once per page; "this person has none" (204) is remembered, a failed
//! call is asked again after a few seconds.

use std::cell::RefCell;
use std::collections::HashMap;

/// How long a failed call waits before the next try (seconds).
const RETRY_AFTER: f64 = 5.0;

enum Pic {
    Asking,
    /// No picture (the server said so): the letter stays.
    None,
    /// Asking failed; try again once the clock passes this time.
    Retry(f64),
    Have(egui::TextureHandle),
}

/// What a call brought back.
pub enum Got {
    Image(egui::ColorImage),
    NoPicture,
    Failed,
}

thread_local! {
    static PICS: RefCell<HashMap<String, Pic>> = RefCell::new(HashMap::new());
    static EVENTS: RefCell<Vec<(String, Got)>> = const { RefCell::new(Vec::new()) };
}

/// The one address of a person's picture: absolute, username percent-encoded.
pub fn url(username: &str) -> String {
    let mut s = String::from("/api/avatar/");
    for b in username.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

/// An answer from the network (also the test hook for the unit tests).
pub fn deliver(ctx: &egui::Context, username: &str, got: Got) {
    EVENTS.with(|e| e.borrow_mut().push((username.to_string(), got)));
    ctx.request_repaint();
}

fn take_events(ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    for (who, got) in EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut())) {
        let pic = match got {
            Got::Image(i) => Pic::Have(ctx.load_texture(format!("avatar:{who}"), i, egui::TextureOptions::LINEAR)),
            Got::NoPicture => Pic::None,
            Got::Failed => {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(RETRY_AFTER + 0.05));
                Pic::Retry(now + RETRY_AFTER)
            }
        };
        PICS.with(|p| p.borrow_mut().insert(who, pic));
    }
}

/// `username`'s picture, if they have one. Asks the server once, then remembers.
pub fn picture(ctx: &egui::Context, username: &str) -> Option<egui::TextureHandle> {
    if username.is_empty() {
        return None;
    }
    take_events(ctx);
    let now = ctx.input(|i| i.time);
    let ask = PICS.with(|p| {
        let mut p = p.borrow_mut();
        match p.get(username) {
            Some(Pic::Have(t)) => return (Some(t.clone()), false),
            Some(Pic::Asking | Pic::None) => return (None, false),
            Some(Pic::Retry(at)) if *at > now => return (None, false),
            _ => {}
        }
        p.insert(username.to_string(), Pic::Asking);
        (None, true)
    });
    if ask.1 {
        request(ctx, username);
    }
    ask.0
}

/// Whether an answer means "there is no picture" for good: 204 is what the server says of somebody without one.
#[cfg(any(target_arch = "wasm32", test))]
fn is_none(status: u16) -> bool {
    matches!(status, 204 | 401 | 403 | 404)
}

#[cfg(not(target_arch = "wasm32"))]
fn request(_ctx: &egui::Context, _username: &str) {}

#[cfg(target_arch = "wasm32")]
fn request(ctx: &egui::Context, username: &str) {
    let (ctx, who) = (ctx.clone(), username.to_string());
    wasm_bindgen_futures::spawn_local(async move {
        let got = match web::fetch(&url(&who)).await {
            Some((200, bytes)) => web::decode(bytes, 256).await.map_or(Got::NoPicture, Got::Image),
            Some((status, _)) if is_none(status) => Got::NoPicture,
            _ => Got::Failed,
        };
        deliver(&ctx, &who, got);
    });
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen_futures::JsFuture;

    pub async fn fetch(url: &str) -> Option<(u16, Vec<u8>)> {
        let w = web_sys::window()?;
        let init = web_sys::RequestInit::new();
        init.set_method("GET");
        init.set_credentials(web_sys::RequestCredentials::SameOrigin);
        let req = web_sys::Request::new_with_str_and_init(url, &init).ok()?;
        let resp: web_sys::Response = JsFuture::from(w.fetch_with_request(&req)).await.ok()?.dyn_into().ok()?;
        let buf = JsFuture::from(resp.array_buffer().ok()?).await.ok()?;
        Some((resp.status(), js_sys::Uint8Array::new(&buf).to_vec()))
    }

    /// The browser decodes the JPEG; the pixels come back through a canvas.
    pub async fn decode(bytes: Vec<u8>, max: u32) -> Option<egui::ColorImage> {
        let w = web_sys::window()?;
        let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(&bytes[..]));
        let blob = web_sys::Blob::new_with_u8_array_sequence(&parts).ok()?;
        let bmp: web_sys::ImageBitmap = JsFuture::from(w.create_image_bitmap_with_blob(&blob).ok()?).await.ok()?.dyn_into().ok()?;
        let longest = bmp.width().max(bmp.height()).max(1);
        let s = (max as f64 / longest as f64).min(1.0);
        let (bw, bh) = (((bmp.width() as f64 * s).round() as u32).max(1), ((bmp.height() as f64 * s).round() as u32).max(1));
        let canvas = web_sys::OffscreenCanvas::new(bw, bh).ok()?;
        let cx: web_sys::OffscreenCanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
        cx.draw_image_with_image_bitmap_and_dw_and_dh(&bmp, 0.0, 0.0, bw as f64, bh as f64).ok()?;
        bmp.close();
        let data = cx.get_image_data(0.0, 0.0, bw as f64, bh as f64).ok()?;
        Some(egui::ColorImage::from_rgba_unmultiplied([bw as usize, bh as usize], &data.data()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Card 661: 204 counted as a failure, so somebody without a picture was asked for every 5 s, for ever.
    #[test]
    fn somebody_without_a_picture_is_not_asked_for_again() {
        assert!([204, 401, 403, 404].into_iter().all(is_none));
        assert!(![200, 429, 500, 502, 503].into_iter().any(is_none), "these are asked again or shown");
    }

    #[test]
    fn every_server_call_is_an_absolute_url() {
        // A page under /docs/ or /slides/ resolves a relative url to the HTML fallback, never the API.
        for who in ["ada", "Ada Lovelace", "j@x.y", "é"] {
            let u = url(who);
            assert!(u.starts_with("/api/avatar/"), "relative url from the avatar loader: {u}");
            assert!(!u[12..].contains(['/', ' ', '@']), "username not encoded: {u}");
        }
        assert_eq!(url("Ada Lovelace"), "/api/avatar/Ada%20Lovelace");
    }

    #[test]
    fn a_delivered_picture_is_returned_and_a_missing_one_is_remembered() {
        let ctx = egui::Context::default();
        assert!(picture(&ctx, "ada").is_none(), "first ask: nothing yet");
        deliver(&ctx, "ada", Got::Image(egui::ColorImage::example()));
        assert!(picture(&ctx, "ada").is_some(), "the picture is returned once it arrived");
        deliver(&ctx, "bob", Got::NoPicture);
        assert!(picture(&ctx, "bob").is_none());
        assert!(picture(&ctx, "").is_none());
    }

    /// Card 326: Docs and Slides built `Me` without a picture, so the letter always showed. Both
    /// headers must hand the shared loader's picture to the account button.
    #[test]
    fn docs_and_slides_headers_pass_the_loaded_picture() {
        for (app, src) in
            [("docs", include_str!("../../../../stardocs/app/src/shell.rs")), ("slides", include_str!("../../../../slides/app/src/shell.rs"))]
        {
            assert!(src.contains("starbase_design::avatar_pic::picture("), "{app} header never loads the picture");
        }
    }
}
