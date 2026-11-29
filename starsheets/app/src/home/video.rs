//! The browser's own `<video>` (with its own controls) laid over the photo viewer's picture area
//! while a video is shown. egui draws no video, so this is a real page element placed over the
//! canvas each frame; the top bar and the Info panel stay egui's and stay clickable, because the
//! element covers only the picture area. It never keeps the keyboard: when it takes focus the
//! canvas gets it back, so the arrow keys, Esc and the viewer's other keys keep working.
//! Native builds (tests) have no page: both calls do nothing.

use egui::Rect;

/// The id of the element, for tests (`document.getElementById`).
#[cfg(target_arch = "wasm32")]
pub(super) const VIDEO_ID: &str = "starbase_photo_video";

/// What the "can't play" card says, shared by Drive's preview and Photos' viewer.
pub(super) fn cant_play_title(audio: bool) -> &'static str {
    if audio { "This sound can't be played here" } else { "This video can't be played here" }
}

/// The reason line: the browser plays only some formats, and the file itself is fine.
pub(super) fn cant_play_reason() -> &'static str {
    "Your browser can't play this file's format. Download it to play it on your computer."
}

/// The card shown instead of a black box when the browser's player reports an error: a message and
/// a Download button. Returns true when Download was clicked. Targets for the test hook:
/// `cant_play_card`, `cant_play_download`.
pub(super) fn cant_play_card(ui: &mut egui::Ui, area: Rect, audio: bool) -> bool {
    let card = Rect::from_center_size(area.center(), egui::vec2(420.0, 190.0).min(area.size()));
    ui.painter().rect_filled(card, 12, egui::Color32::from_gray(48));
    crate::house::target(ui.ctx(), "cant_play_card", card);
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(card.shrink(20.0)).layout(egui::Layout::top_down(egui::Align::Center)));
    c.label(egui::RichText::new(cant_play_title(audio)).size(18.0).color(egui::Color32::WHITE));
    c.add_space(6.0);
    c.label(egui::RichText::new(cant_play_reason()).size(13.0).color(egui::Color32::from_gray(210)));
    c.add_space(16.0);
    let r = c.button("Download");
    crate::house::target(ui.ctx(), "cant_play_download", r.rect);
    r.clicked()
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::{Rect, VIDEO_ID};
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::closure::Closure;

    fn document() -> Option<web_sys::Document> {
        web_sys::window()?.document()
    }

    /// Shows the video of file `id` over `area` (egui points), creating the element if needed.
    pub fn show(id: &str, area: Rect, ppp: f32) {
        let (Some(win), Some(doc)) = (web_sys::window(), document()) else { return };
        let src = format!("api/files/{id}/raw");
        let el = match doc.get_element_by_id(VIDEO_ID) {
            Some(e) => e,
            None => {
                let Ok(e) = doc.create_element("video") else { return };
                e.set_id(VIDEO_ID);
                let _ = e.set_attribute("controls", "");
                let _ = e.set_attribute("autoplay", "");
                let _ = e.set_attribute("playsinline", "");
                let _ = e.set_attribute("preload", "metadata");
                // Clicking the controls must not steal the keyboard from the viewer.
                let give_back = Closure::<dyn FnMut()>::new(|| {
                    if let Some(c) =
                        document().and_then(|d| d.get_element_by_id(crate::web::CANVAS_ID)).and_then(|c| c.dyn_into::<web_sys::HtmlElement>().ok())
                    {
                        let _ = c.focus();
                    }
                });
                for ev in ["focus", "pointerup"] {
                    let _ = e.add_event_listener_with_callback(ev, give_back.as_ref().unchecked_ref());
                }
                give_back.forget();
                if let Some(b) = doc.body() {
                    let _ = b.append_child(&e);
                }
                e
            }
        };
        if el.get_attribute("src").as_deref() != Some(src.as_str()) {
            let _ = el.set_attribute("src", &src);
        }
        let Some(html) = el.dyn_ref::<web_sys::HtmlElement>() else { return };
        // egui points to CSS pixels.
        let k = ppp as f64 / win.device_pixel_ratio().max(0.01);
        let origin =
            doc.get_element_by_id(crate::web::CANVAS_ID).map(|c| c.get_bounding_client_rect()).map(|r| (r.left(), r.top())).unwrap_or((0.0, 0.0));
        let st = html.style();
        for (k2, v) in [
            ("position", "fixed".to_string()),
            ("z-index", "5".to_string()),
            ("background", "#000".to_string()),
            ("left", format!("{}px", origin.0 + area.min.x as f64 * k)),
            ("top", format!("{}px", origin.1 + area.min.y as f64 * k)),
            ("width", format!("{}px", area.width() as f64 * k)),
            ("height", format!("{}px", area.height() as f64 * k)),
        ] {
            let _ = st.set_property(k2, &v);
        }
    }

    /// Whether the player `el` reports an error (a format or codec the browser can't play). Asks
    /// for another look soon while the player has no data yet, since the error arrives on its own.
    pub fn poll(el: &web_sys::Element, ctx: &egui::Context) -> bool {
        let Some(media) = el.dyn_ref::<web_sys::HtmlMediaElement>() else { return false };
        if media.error().is_some() {
            return true;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(400));
        false
    }

    /// The same for the Photos viewer's element.
    pub fn failed(ctx: &egui::Context) -> bool {
        document().and_then(|d| d.get_element_by_id(VIDEO_ID)).is_some_and(|e| poll(&e, ctx))
    }

    /// Removes the element and lets go of its film.
    pub fn hide() {
        if let Some(e) = document().and_then(|d| d.get_element_by_id(VIDEO_ID)) {
            release(&e);
        }
    }

    /// Takes a `<video>`, `<audio>` (or any other element) off the page for good. A film or sound
    /// that was only removed stays loaded (paused) until the browser collects it, and Firefox goes
    /// on offering its media controls (toolbar, media keys, the desktop's player widget) for a
    /// page that shows nothing playing. So: pause it, drop its source and reload it empty, which
    /// ends the browser's media session for it, then remove it.
    pub fn release(el: &web_sys::Element) {
        if let Some(media) = el.dyn_ref::<web_sys::HtmlMediaElement>() {
            let _ = media.pause();
            let _ = el.remove_attribute("src");
            media.load();
        }
        el.remove();
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::Rect;
    pub fn show(_id: &str, _area: Rect, _ppp: f32) {}
    pub fn hide() {}
    pub fn failed(_ctx: &egui::Context) -> bool {
        false
    }
}

pub(super) use imp::{failed, hide, show};
#[cfg(target_arch = "wasm32")]
pub(super) use imp::{poll, release};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_names_the_kind_and_offers_download() {
        assert!(cant_play_title(false).contains("video"));
        assert!(cant_play_title(true).contains("sound"));
        assert!(cant_play_reason().contains("Download"));
        // Drawn once: both test-hook targets exist, and nothing was clicked.
        let ctx = egui::Context::default();
        let mut clicked = true;
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    clicked = cant_play_card(ui, Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0)), false);
                });
            });
        }
        assert!(!clicked);
        let t = crate::house::targets(&ctx);
        assert!(t.get("cant_play_card").is_some() && t.get("cant_play_download").is_some(), "{t}");
    }
}
