//! The colour scheme choice (card 121): Match system (default), Light or Dark.
//!
//! The person's choice wins over the computer's setting. Shared by every app, so nothing here
//! is app specific: the choice, how it is saved in this browser, and how it turns into "dark or
//! not" given what the computer is set to.

/// What the person picked in Settings > Appearance > Colour scheme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scheme {
    /// Follow the computer's light/dark setting, live (the default).
    #[default]
    System,
    Light,
    Dark,
}

impl Scheme {
    /// The three choices in the order the switch shows them.
    pub const ALL: [Scheme; 3] = [Scheme::System, Scheme::Light, Scheme::Dark];

    /// What the switch shows for this choice.
    pub fn label(self) -> &'static str {
        match self {
            Scheme::System => "Match system",
            Scheme::Light => "Light",
            Scheme::Dark => "Dark",
        }
    }

    /// The word stored in the browser (and later on the account): system, light or dark.
    pub fn word(self) -> &'static str {
        match self {
            Scheme::System => "system",
            Scheme::Light => "light",
            Scheme::Dark => "dark",
        }
    }

    /// Reads a stored word; anything unknown or missing is None.
    pub fn parse(word: Option<&str>) -> Option<Scheme> {
        match word? {
            "system" => Some(Scheme::System),
            "light" => Some(Scheme::Light),
            "dark" => Some(Scheme::Dark),
            _ => None,
        }
    }

    /// Whether the apps draw dark, given whether the computer is set to dark.
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Scheme::System => system_dark,
            Scheme::Light => false,
            Scheme::Dark => true,
        }
    }

    /// The "Right now" sentence under the switch.
    pub fn right_now(self, system_dark: bool) -> (String, &'static str) {
        let computer = if system_dark { "dark" } else { "light" };
        let now = if self.is_dark(system_dark) { "dark" } else { "light" };
        match self {
            Scheme::System => (format!("Your computer is set to {computer}, so Starbase is {now}."), "Pick Light or Dark to keep it that way."),
            _ => (
                format!("You picked {now}, so Starbase is {now}."),
                if self.is_dark(system_dark) == system_dark {
                    "Your computer is set the same way."
                } else {
                    "Your computer is set differently, but your choice wins."
                },
            ),
        }
    }
}

/// The browser key; the old Dark switch's key is read once to carry its choice over.
pub const KEY: &str = "starbase.scheme";
const OLD_DARK_KEY: &str = "starbase_drive_dark";

/// The choice from the two stored words (the new one wins, else the old Dark switch, else Match system).
pub fn from_stored(new: Option<&str>, old_dark: Option<&str>) -> Scheme {
    Scheme::parse(new).unwrap_or(match old_dark {
        Some("1") => Scheme::Dark,
        _ => Scheme::System,
    })
}

/// The choice stored in this browser (Match system when none; always so off the browser).
pub fn load() -> Scheme {
    #[cfg(target_arch = "wasm32")]
    {
        let get = |k: &str| web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item(k).ok().flatten());
        let (new, old) = (get(KEY), get(OLD_DARK_KEY));
        let scheme = from_stored(new.as_deref(), old.as_deref());
        if new.is_none() && old.is_some() {
            save(scheme); // carry the old Dark switch over once
        }
        scheme
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = OLD_DARK_KEY;
        Scheme::System
    }
}

/// Remembers the choice in this browser.
pub fn save(scheme: Scheme) {
    #[cfg(target_arch = "wasm32")]
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item(KEY, scheme.word());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = scheme;
}

/// For apps that hold a plain "dark?" flag (Docs, Slides): the flag follows the saved choice and the
/// computer's setting live. A change made in another tab (storage event) or in the computer's
/// light/dark setting updates it and repaints. One implementation for every app (card 121).
#[cfg(all(target_arch = "wasm32", feature = "egui"))]
pub fn watch_dark(ctx: &egui::Context) -> std::rc::Rc<std::cell::Cell<bool>> {
    use wasm_bindgen::JsCast;
    let media = web_sys::window().and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten());
    let computer = std::rc::Rc::new(std::cell::Cell::new(media.as_ref().is_some_and(|m| m.matches())));
    let dark = std::rc::Rc::new(std::cell::Cell::new(load().is_dark(computer.get())));
    let refresh = {
        let (dark, computer, ctx, media) = (dark.clone(), computer.clone(), ctx.clone(), media.clone());
        move || {
            if let Some(m) = &media {
                computer.set(m.matches());
            }
            let next = load().is_dark(computer.get());
            if dark.replace(next) != next {
                ctx.request_repaint();
            }
        }
    };
    let on_change = wasm_bindgen::closure::Closure::<dyn Fn()>::new(refresh);
    if let Some(window) = web_sys::window() {
        let _ = window.add_event_listener_with_callback("storage", on_change.as_ref().unchecked_ref());
    }
    if let Some(m) = &media {
        let _ = m.add_event_listener_with_callback("change", on_change.as_ref().unchecked_ref());
    }
    // The choice saved to the account (card 142) wins over this browser's copy: the settings
    // engine learns it at sign-in and on focus, and `follow_account` (called every frame) runs
    // `refresh` when it changes.
    REFRESH.with(|r| *r.borrow_mut() = Some(on_change.as_ref().unchecked_ref::<js_sys::Function>().clone()));
    on_change.forget();
    dark
}

#[cfg(all(target_arch = "wasm32", feature = "egui"))]
thread_local! {
    /// `watch_dark`'s refresh, run when the account's choice reaches this page.
    static REFRESH: std::cell::RefCell<Option<js_sys::Function>> = const { std::cell::RefCell::new(None) };
}

/// The account's colour scheme to take now (card 142 slice 3), given the account's `scheme`
/// setting as the settings engine holds it and the one this page last took. `None` = keep what
/// this browser has: the account's choice is not known (not signed in, not read yet, the copy was
/// dropped), it is the default/reset, it does not read, or it was already taken.
#[cfg(feature = "settings")]
pub fn account_choice(account: Option<&serde_json::Value>, taken: Option<Scheme>) -> Option<Scheme> {
    let s = Scheme::parse(account?.as_str())?;
    (taken != Some(s)).then_some(s)
}

#[cfg(feature = "settings")]
thread_local! {
    /// The account choice this page last took (so a local preview is not undone every frame).
    static TAKEN: std::cell::Cell<Option<Scheme>> = const { std::cell::Cell::new(None) };
}

/// Call every frame after `settings_sync::tick`: when the account's colour scheme changes (first
/// read, or another computer's change picked up on focus) it is kept in this browser for the next
/// load and returned, and Docs/Slides' `watch_dark` flag is refreshed. Drive takes the returned
/// value into its own cache.
#[cfg(feature = "settings")]
pub fn follow_account() -> Option<Scheme> {
    let s = account_choice(crate::settings_sync::get("scheme").as_ref(), TAKEN.with(std::cell::Cell::get))?;
    TAKEN.with(|t| t.set(Some(s)));
    if load() != s {
        save(s);
    }
    #[cfg(all(target_arch = "wasm32", feature = "egui"))]
    REFRESH.with(|r| {
        if let Some(f) = r.borrow().as_ref() {
            let _ = f.call0(&wasm_bindgen::JsValue::NULL);
        }
    });
    Some(s)
}

/// Saves the person's own choice to their account through the settings engine (card 142): used
/// here at once, sent shortly. `Err` = not saved to the account (nobody known to be signed in
/// yet); this browser keeps it.
#[cfg(feature = "settings")]
pub fn save_to_account(s: Scheme) -> Result<(), String> {
    crate::settings_sync::set("scheme", serde_json::Value::from(s.word()))?;
    TAKEN.with(|t| t.set(Some(s)));
    Ok(())
}

thread_local! {
    static SEEN: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static FAKE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether the loading screen is dark: the head script in each app's index.html puts `sb-dark` on
/// `<html>` from the saved choice, the computer's setting, and Photos (always dark). An app starts in
/// this look so its first frame matches the loading screen, with no light frame in between (card 256).
pub fn page_starts_dark() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
            .is_some_and(|e| e.class_name().split_whitespace().any(|c| c == "sb-dark"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    false
}

/// Takes the loading screen away once the app has painted its first frame (card 256). Removing it as
/// soon as the app has started showed the bare page for a moment before the first frame. eframe asks for
/// its first frame when it starts, so two animation frames later that frame is on screen.
#[cfg(target_arch = "wasm32")]
pub fn remove_after_first_paint(el: web_sys::Element) {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        el.remove();
        return;
    };
    let again = window.clone();
    let second = wasm_bindgen::closure::Closure::once_into_js(move || el.remove());
    let first = wasm_bindgen::closure::Closure::once_into_js(move || {
        let _ = again.request_animation_frame(second.unchecked_ref());
    });
    let _ = window.request_animation_frame(first.unchecked_ref());
}

/// Pretends the computer is set to dark (true) or light (false); None stops pretending. For tests.
pub fn fake_system(dark: Option<bool>) {
    FAKE.with(|c| c.set(dark));
}

/// Notes what the computer is set to (`Some(true)` = dark; the browser's `prefers-color-scheme`,
/// which egui hands over on every frame, so it changes live while the page is open). Call once per frame.
pub fn observe(system_dark: Option<bool>) {
    if system_dark.is_some() {
        SEEN.with(|c| c.set(system_dark));
    }
}

/// Whether the computer is set to dark, as last observed (the browser's media query until then).
pub fn system_dark() -> bool {
    FAKE.with(|c| c.get()).or_else(|| SEEN.with(|c| c.get())).unwrap_or_else(browser_dark)
}

/// The browser's own answer before egui has passed one on (the first frame), so a computer set to dark
/// does not start light (card 256). Light off the browser.
fn browser_dark() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window().and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten()).is_some_and(|m| m.matches())
    }
    #[cfg(not(target_arch = "wasm32"))]
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_wins_over_the_computer() {
        for sys in [true, false] {
            assert!(Scheme::Dark.is_dark(sys));
            assert!(!Scheme::Light.is_dark(sys));
            assert_eq!(Scheme::System.is_dark(sys), sys);
        }
    }

    #[test]
    fn words_round_trip_and_junk_is_ignored() {
        for s in Scheme::ALL {
            assert_eq!(Scheme::parse(Some(s.word())), Some(s));
        }
        assert_eq!(Scheme::parse(Some("blue")), None);
        assert_eq!(Scheme::parse(None), None);
        assert_eq!(Scheme::default(), Scheme::System);
    }

    #[cfg(feature = "settings")]
    #[test]
    fn the_account_choice_is_taken_once_and_only_when_it_reads() {
        use serde_json::json;
        // Not known yet / dropped copy / reset to default / junk: keep this browser's choice.
        assert_eq!(account_choice(None, None), None);
        assert_eq!(account_choice(Some(&json!(null)), Some(Scheme::Dark)), None);
        assert_eq!(account_choice(Some(&json!("purple")), None), None);
        assert_eq!(account_choice(Some(&json!(3)), None), None);
        // A choice made on another computer is taken; the same one again is not re-applied.
        assert_eq!(account_choice(Some(&json!("dark")), None), Some(Scheme::Dark));
        assert_eq!(account_choice(Some(&json!("dark")), Some(Scheme::Dark)), None);
        assert_eq!(account_choice(Some(&json!("system")), Some(Scheme::Dark)), Some(Scheme::System));
    }

    #[test]
    fn the_old_dark_switch_carries_over_once() {
        assert_eq!(from_stored(None, Some("1")), Scheme::Dark);
        assert_eq!(from_stored(None, Some("0")), Scheme::System);
        assert_eq!(from_stored(None, None), Scheme::System);
        assert_eq!(from_stored(Some("light"), Some("1")), Scheme::Light);
    }

    #[test]
    fn match_system_follows_a_faked_computer_setting() {
        fake_system(Some(true));
        assert!(Scheme::System.is_dark(system_dark()));
        fake_system(Some(false));
        assert!(!Scheme::System.is_dark(system_dark()));
        fake_system(None);
    }

    #[test]
    fn right_now_names_the_computer_and_the_result() {
        assert_eq!(Scheme::System.right_now(false).0, "Your computer is set to light, so Starbase is light.");
        assert!(Scheme::Dark.right_now(false).0.contains("dark"));
    }
}
