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
pub const OLD_DARK_KEY: &str = "starbase_drive_dark";

/// The choice from the two stored words (the new one wins, else the old Dark switch, else Match system).
pub fn from_stored(new: Option<&str>, old_dark: Option<&str>) -> Scheme {
    Scheme::parse(new).unwrap_or(match old_dark {
        Some("1") => Scheme::Dark,
        _ => Scheme::System,
    })
}

/// This browser's key naming whose account the stored colour scheme was taken from (card 142
/// slice 4, review r1 M1). Set whenever an account's choice is written here; a value without it
/// is this computer's own (chosen before the settings engine), the only kind the one-time
/// question may offer or import. Sign-out leaves both keys, so the next person never mistakes
/// the last person's account choice for this computer's.
pub const FROM_KEY: &str = "starbase.scheme.from";

#[cfg(not(target_arch = "wasm32"))]
thread_local! {
    /// Off the browser (tests): this browser's stored keys live here.
    static STORED: std::cell::RefCell<std::collections::HashMap<String, String>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// One of this browser's stored keys (`None` = not set or no storage).
pub fn stored(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item(key).ok().flatten());
    #[cfg(not(target_arch = "wasm32"))]
    STORED.with(|m| m.borrow().get(key).cloned())
}

pub(crate) fn store(key: &str, v: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item(key, v);
    }
    #[cfg(not(target_arch = "wasm32"))]
    STORED.with(|m| m.borrow_mut().insert(key.to_string(), v.to_string()));
}

/// Tests: removes one of the stored keys (as a browser that never had it).
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn forget(key: &str) {
    unstore(key);
}

/// The choice stored in this browser (Match system when none).
pub fn load() -> Scheme {
    let (new, old) = (stored(KEY), stored(OLD_DARK_KEY));
    let scheme = from_stored(new.as_deref(), old.as_deref());
    if new.is_none() && old.is_some() {
        save(scheme); // carry the old Dark switch over once
    }
    scheme
}

/// Remembers the choice in this browser. With "Only on this computer" on, it is also kept as the
/// signed-in person's own local choice and marked as theirs (review r3 M1).
pub fn save(scheme: Scheme) {
    store(KEY, scheme.word());
    if let Some(p) = person().filter(|p| only_here_for(p)) {
        store(&here_key(&p), scheme.word());
        mark_from_account(&p);
    }
}

/// Marks the stored choice as taken from `owner`'s account (see [`FROM_KEY`]).
pub fn mark_from_account(owner: &str) {
    store(FROM_KEY, if owner.is_empty() { "?" } else { owner });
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

/// The account's colour scheme to take now (card 142 slice 3), given what the settings engine
/// holds for `scheme` (a reset is `Null`), the one this page last took, and whether this computer
/// keeps its own ("Only on this computer"). `None` = keep what this browser has: the switch is on,
/// the account never chose one or is not known yet (not signed in, not read yet, the copy was
/// dropped), it does not read, or it was already taken. A reset means Match system.
#[cfg(feature = "settings")]
pub fn account_choice(account: Option<&serde_json::Value>, taken: Option<Scheme>, only_here: bool) -> Option<Scheme> {
    if only_here {
        return None;
    }
    let a = account?;
    let s = if a.is_null() { Scheme::System } else { Scheme::parse(a.as_str())? };
    (taken != Some(s)).then_some(s)
}

/// This browser's OLD key for "Only on this computer" (slice 3b: `"1"` = on, for whoever was
/// signed in). Review r3 M1: it was browser-wide, so the next person to sign in saw the last
/// person's local choice. It is no longer read as a switch: its presence only marks the stored
/// scheme as left by somebody (never this computer's own, never uploaded, never shown to the next
/// person). It is left in place, never deleted.
pub const HERE_KEY: &str = "starbase.scheme.here";

/// The person's own "Only on this computer" key (review r3 M1, lead decision 11 Dec): set = the
/// switch is on for `owner`, and its value is `owner`'s local colour scheme. Nobody else reads it,
/// and `owner` gets it back on signing in again.
pub fn here_key(owner: &str) -> String {
    format!("{HERE_KEY}.{owner}")
}

thread_local! {
    /// The switch for this page while nobody is known to be signed in (never stored, so never
    /// anyone else's).
    static HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(not(target_arch = "wasm32"))]
thread_local! {
    /// Off the browser (tests): who is signed in.
    static PERSON: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Tests: `owner` signs in (`None` = signed out).
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn sign_in(owner: Option<&str>) {
    PERSON.with(|p| *p.borrow_mut() = owner.map(str::to_string));
}

/// Who is signed in on this page (`None` = nobody known yet).
#[cfg(not(target_arch = "wasm32"))]
fn person() -> Option<String> {
    PERSON.with(|p| p.borrow().clone()).filter(|o| !o.is_empty())
}
#[cfg(all(target_arch = "wasm32", feature = "settings"))]
fn person() -> Option<String> {
    crate::settings_sync::owner()
}
#[cfg(all(target_arch = "wasm32", not(feature = "settings")))]
fn person() -> Option<String> {
    None
}

pub(crate) fn unstore(key: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.remove_item(key);
    }
    #[cfg(not(target_arch = "wasm32"))]
    STORED.with(|m| m.borrow_mut().remove(key));
}

/// Whether this computer keeps its own colour scheme instead of the account's, for the person
/// signed in (review r3 M1: never another person's switch).
pub fn only_here() -> bool {
    match person() {
        Some(p) => only_here_for(&p),
        None => HERE.with(std::cell::Cell::get),
    }
}

/// Whether `owner` turned "Only on this computer" on here.
pub fn only_here_for(owner: &str) -> bool {
    !owner.is_empty() && stored(&here_key(owner)).is_some()
}

/// Turns "Only on this computer" on or off for the person signed in. On: the scheme shown now is
/// kept as theirs. Turned off, the next frame takes the account's choice again.
pub fn set_only_here(on: bool) {
    if let Some(p) = person() {
        if on {
            store(&here_key(&p), load().word());
            mark_from_account(&p);
        } else {
            unstore(&here_key(&p));
        }
    }
    HERE.with(|h| h.set(on));
    #[cfg(feature = "settings")]
    if !on {
        TAKEN.with(|t| t.set(None));
    }
}

/// The line under the "Only on this computer" switch (mockup v1, screens 1 and 2). `account` =
/// the account's choice (`None` = never chosen or reset: Match system).
pub fn only_here_line(on: bool, here: Scheme, account: Option<Scheme>) -> String {
    if on {
        format!("This computer shows {}. Your other computers keep {}.", here.label(), account.unwrap_or_default().label())
    } else {
        "Off: this choice is saved to your account and is the same on every computer you sign in to.".to_string()
    }
}

/// The account's own choice as the settings engine holds it (`None` = never chosen, reset, or
/// not known yet).
#[cfg(feature = "settings")]
pub fn account_scheme() -> Option<Scheme> {
    Scheme::parse(crate::settings_sync::get("scheme")?.as_str())
}

/// What Undo needs after [`reset_all`]: whose reset it was, the account values it cleared, and
/// this computer's switch and colour scheme before it.
#[cfg(feature = "settings")]
#[derive(Clone, Debug, PartialEq)]
pub struct ResetUndo {
    pub owner: String,
    pub before: serde_json::Map<String, serde_json::Value>,
    pub only_here: bool,
    pub here: Scheme,
}

/// "Reset my settings to the defaults" (card 142 slice 3b): every account setting goes back to
/// its default (saved as dated empty values, so other computers follow), "Only on this computer"
/// is turned off and this computer shows Match system. `Err` = nothing changed at all.
#[cfg(feature = "settings")]
pub fn reset_all() -> Result<ResetUndo, String> {
    let owner = crate::settings_sync::owner().ok_or("Not signed in yet, so nothing was reset.")?;
    reset_with(&owner, crate::settings_sync::reset_all)
}

/// [`reset_all`] with the account part given (`reset` = the settings engine's reset).
#[cfg(feature = "settings")]
pub fn reset_with(owner: &str, reset: impl FnOnce() -> Result<serde_json::Map<String, serde_json::Value>, String>) -> Result<ResetUndo, String> {
    let (only, here) = (only_here(), load());
    let before = reset()?;
    set_only_here(false);
    save(Scheme::System);
    Ok(ResetUndo { owner: owner.to_string(), before, only_here: only, here })
}

/// Undo for [`reset_all`]: the account values come back (those not chosen again since), and so
/// do this computer's switch and colour scheme. Returns the scheme this computer shows now.
/// `Err` = someone else is signed in now; nothing changed.
#[cfg(feature = "settings")]
pub fn undo_reset(u: &ResetUndo) -> Result<Scheme, String> {
    undo_with(u, crate::settings_sync::undo_reset, || crate::settings_sync::raw("scheme"))
}

/// [`undo_reset`] with the account parts given (`undo` = the settings engine's undo, `account` =
/// the account's scheme after it).
#[cfg(feature = "settings")]
pub fn undo_with(
    u: &ResetUndo,
    undo: impl FnOnce(&str, &serde_json::Map<String, serde_json::Value>) -> Result<Vec<String>, String>,
    account: impl FnOnce() -> Option<serde_json::Value>,
) -> Result<Scheme, String> {
    undo(&u.owner, &u.before)?;
    if u.only_here {
        set_only_here(true);
        save(u.here);
        return Ok(u.here);
    }
    set_only_here(false);
    let s = account_choice(account().as_ref(), None, false).unwrap_or(u.here);
    save(s);
    Ok(s)
}

/// How long a reset's Undo waits: the snackbar's 8 s.
pub const RESET_UNDO_MS: u64 = 8_000;

/// The reset Undo waiting in this browser tab (review r1 M1, S1). It lives only in the tab that
/// reset (other tabs never see it) and ends when its 8 s snackbar ends or is replaced, or when
/// the person signed in changes (sign-out, someone else signing in).
#[cfg(feature = "settings")]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResetWait {
    held: Option<(ResetUndo, u64)>,
}

#[cfg(feature = "settings")]
impl ResetWait {
    /// Call every frame: `owner` = who is signed in now, `snack` = the reset's own snackbar is
    /// still showing. Ends the record when any of the three no longer holds.
    pub fn tick(&mut self, now: u64, owner: Option<&str>, snack: bool) {
        if self.held.as_ref().is_some_and(|(u, until)| !snack || now >= *until || owner != Some(u.owner.as_str())) {
            self.held = None;
        }
    }

    /// The record still waiting (after [`Self::tick`]).
    pub fn waiting(&self) -> Option<&ResetUndo> {
        self.held.as_ref().map(|(u, _)| u)
    }

    /// Reset clicked: while an Undo is waiting a second reset does nothing at all (`Ok(false)`;
    /// the first record, the one Undo needs, is kept). Else `run` resets and its record waits
    /// [`RESET_UNDO_MS`] (`Ok(true)`: show the snackbar).
    pub fn reset(&mut self, now: u64, run: impl FnOnce() -> Result<ResetUndo, String>) -> Result<bool, String> {
        if self.held.is_some() {
            return Ok(false);
        }
        self.held = Some((run()?, now + RESET_UNDO_MS));
        Ok(true)
    }

    /// The snackbar's Undo was clicked: the record, if it is still waiting for `owner` and the
    /// snackbar clicked is the reset's own (`snack`). It is used once.
    pub fn take(&mut self, now: u64, owner: Option<&str>, snack: bool) -> Option<ResetUndo> {
        self.tick(now, owner, snack);
        self.held.take().map(|(u, _)| u)
    }
}

/// The reset snackbar's own name on the shared message bar: its Undo fires only for the reset,
/// and no other snackbar's Undo (Folders, Photos) reaches it (review r1 S1).
#[cfg(all(feature = "settings", feature = "egui"))]
pub const RESET_BAR: &str = "settings-reset";

/// Shows the reset's message with its Undo (see [`RESET_BAR`]).
#[cfg(all(feature = "settings", feature = "egui"))]
pub fn say_reset(ctx: &egui::Context, text: &str) {
    crate::ui::message_bar::say_firm(ctx, RESET_BAR, text, Some("Undo"));
}

/// Once a frame, before the Settings tabs: the record to undo now when the reset's Undo was
/// clicked (inside 8 s, same person); else it ends the record once its message is gone. Another
/// screen may draw the bar earlier in the frame (Drive's share dialog does), which takes the
/// message down as Undo is clicked, so the click is read before "is the message still showing".
#[cfg(all(feature = "settings", feature = "egui"))]
pub fn reset_frame(wait: &mut ResetWait, ctx: &egui::Context, now: u64, owner: Option<&str>) -> Option<ResetUndo> {
    if crate::ui::message_bar::take_action(ctx, RESET_BAR) {
        return wait.take(now, owner, true);
    }
    let showing = crate::ui::message_bar::current(ctx).is_some_and(|m| m.owner == RESET_BAR);
    wait.tick(now, owner, showing);
    None
}

/// What turning "Only on this computer" off shows (review r1 S2, James: off = this computer
/// follows the account again): the account's choice (`account` = its raw value), Match system
/// when it never chose or was reset. This computer's own scheme is never sent.
#[cfg(feature = "settings")]
pub fn off_scheme(account: Option<&serde_json::Value>) -> Scheme {
    account_choice(account, None, false).unwrap_or(Scheme::System)
}

/// The colour scheme part of the Settings window's draft (review r1 S2): only a scheme picked
/// while "Only on this computer" is off is for the account.
#[cfg(feature = "settings")]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SchemeDraft {
    for_account: Option<Scheme>,
}

#[cfg(feature = "settings")]
impl SchemeDraft {
    /// A scheme was picked (after the switch, if both moved this frame).
    pub fn picked(&mut self, s: Scheme) {
        self.for_account = (!only_here()).then_some(s);
    }

    /// The switch moved to `on`. Off: this computer follows the account again; the scheme to
    /// show now is returned (kept in this browser), and nothing of this computer's is sent.
    pub fn switched(&mut self, on: bool, account: Option<&serde_json::Value>) -> Option<Scheme> {
        self.switched_for(on, account, &crate::settings_sync::owner().unwrap_or_default())
    }

    /// [`switched`](Self::switched) for `owner`, the person signed in: the account's scheme kept
    /// here is marked as `owner`'s account's (review r2 M1b), so it is never the next person's.
    pub fn switched_for(&mut self, on: bool, account: Option<&serde_json::Value>, owner: &str) -> Option<Scheme> {
        self.for_account = None;
        if on {
            return None;
        }
        let s = off_scheme(account);
        TAKEN.with(|t| t.set(Some(s)));
        save(s);
        mark_from_account(owner);
        Some(s)
    }

    /// What Save sends to the account (`None` = nothing).
    pub fn to_send(&self) -> Option<Scheme> {
        self.for_account.filter(|_| !only_here())
    }
}

#[cfg(feature = "settings")]
thread_local! {
    /// The account choice this page last took (so a local preview is not undone every frame).
    static TAKEN: std::cell::Cell<Option<Scheme>> = const { std::cell::Cell::new(None) };
    /// The person whose "Only on this computer" choice this page has already shown.
    static RESTORED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Call every frame after `settings_sync::tick`: when the account's colour scheme changes (first
/// read, or another computer's change picked up on focus) it is kept in this browser for the next
/// load and returned, and Docs/Slides' `watch_dark` flag is refreshed. Drive takes the returned
/// value into its own cache.
#[cfg(feature = "settings")]
pub fn follow_account() -> Option<Scheme> {
    let owner = crate::settings_sync::owner().unwrap_or_default();
    let s = follow_with(crate::settings_sync::raw("scheme").as_ref(), &owner)?;
    #[cfg(all(target_arch = "wasm32", feature = "egui"))]
    REFRESH.with(|r| {
        if let Some(f) = r.borrow().as_ref() {
            let _ = f.call0(&wasm_bindgen::JsValue::NULL);
        }
    });
    Some(s)
}

/// [`follow_account`]'s work given what the engine holds for `scheme` and whose copy it is: the
/// account's choice is kept in this browser, marked as `owner`'s account's (review r1 M1). When
/// `owner`'s account never chose one but this browser holds another account's (person A signed
/// out, person B signed in), B starts from the default, Match system (James, 11 Dec).
#[cfg(feature = "settings")]
pub fn follow_with(account: Option<&serde_json::Value>, owner: &str) -> Option<Scheme> {
    // Review r3 M1: "Only on this computer" is the person's own. On for `owner`: their local
    // choice is shown, once per page (a stale tab never fights another tab), and the account's
    // choice is taken afresh when it goes off or someone else signs in.
    if only_here_for(owner) {
        TAKEN.with(|t| t.set(None));
        if RESTORED.with(|r| r.borrow().as_deref() == Some(owner)) {
            return None;
        }
        RESTORED.with(|r| *r.borrow_mut() = Some(owner.to_string()));
        let mine = Scheme::parse(stored(&here_key(owner)).as_deref())?;
        save(mine);
        mark_from_account(owner);
        return Some(mine);
    }
    RESTORED.with(|r| *r.borrow_mut() = None);
    // Left by somebody else: marked as another person's, or unmarked under the old browser-wide
    // switch (slice 3b, review r3 M1: ignored for anyone).
    let foreign = match stored(FROM_KEY) {
        Some(f) => f != owner,
        None => stored(HERE_KEY).is_some(),
    };
    if account.is_none() && !owner.is_empty() && foreign {
        TAKEN.with(|t| t.set(Some(Scheme::System)));
        save(Scheme::System);
        mark_from_account(owner);
        return Some(Scheme::System);
    }
    let s = account_choice(account, TAKEN.with(std::cell::Cell::get), false)?;
    TAKEN.with(|t| t.set(Some(s)));
    if load() != s {
        save(s);
    }
    mark_from_account(owner);
    Some(s)
}

/// Tests: a new page (tab) of the same browser: what the page remembers starts empty, the
/// browser's stored keys are shared.
#[cfg(all(test, feature = "settings", not(target_arch = "wasm32")))]
pub(crate) fn new_page() -> (Option<Scheme>, Option<String>) {
    (TAKEN.with(|t| t.replace(None)), RESTORED.with(|r| r.borrow_mut().take()))
}

/// Tests: back to a page left by [`new_page`] (its returned state).
#[cfg(all(test, feature = "settings", not(target_arch = "wasm32")))]
pub(crate) fn back_to_page(page: (Option<Scheme>, Option<String>)) {
    TAKEN.with(|t| t.set(page.0));
    RESTORED.with(|r| *r.borrow_mut() = page.1);
}

/// Saves the person's own choice to their account through the settings engine (card 142): used
/// here at once, sent shortly. `Err` = not saved to the account (nobody known to be signed in
/// yet); this browser keeps it.
#[cfg(feature = "settings")]
pub fn save_to_account(s: Scheme) -> Result<(), String> {
    crate::settings_sync::set("scheme", serde_json::Value::from(s.word()))?;
    TAKEN.with(|t| t.set(Some(s)));
    // This browser's copy is now the account's, not this computer's own (review r1 M1).
    mark_from_account(&crate::settings_sync::owner().unwrap_or_default());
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
        // Never chosen / not known yet / dropped copy / junk: keep this browser's choice.
        assert_eq!(account_choice(None, None, false), None);
        assert_eq!(account_choice(Some(&json!("purple")), None, false), None);
        assert_eq!(account_choice(Some(&json!(3)), None, false), None);
        // A choice made on another computer is taken; the same one again is not re-applied.
        assert_eq!(account_choice(Some(&json!("dark")), None, false), Some(Scheme::Dark));
        assert_eq!(account_choice(Some(&json!("dark")), Some(Scheme::Dark), false), None);
        assert_eq!(account_choice(Some(&json!("system")), Some(Scheme::Dark), false), Some(Scheme::System));
        // A reset on another computer (a dated empty value) means Match system here too (slice 3b).
        assert_eq!(account_choice(Some(&json!(null)), Some(Scheme::Dark), false), Some(Scheme::System));
    }

    #[cfg(feature = "settings")]
    #[test]
    fn only_on_this_computer_keeps_this_computers_choice() {
        use serde_json::json;
        assert_eq!(account_choice(Some(&json!("dark")), None, true), None);
        assert_eq!(account_choice(Some(&json!(null)), Some(Scheme::Light), true), None);
        set_only_here(true);
        assert!(only_here());
        set_only_here(false);
        assert!(!only_here());
    }

    #[test]
    fn the_line_under_the_switch_says_what_other_computers_keep() {
        assert_eq!(
            only_here_line(false, Scheme::Dark, Some(Scheme::Dark)),
            "Off: this choice is saved to your account and is the same on every computer you sign in to."
        );
        assert_eq!(only_here_line(true, Scheme::Light, Some(Scheme::Dark)), "This computer shows Light. Your other computers keep Dark.");
        assert_eq!(only_here_line(true, Scheme::Dark, None), "This computer shows Dark. Your other computers keep Match system.");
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

    /// Review r1 M1: a second Reset (a double-click) while Undo waits keeps the first record, so
    /// Undo puts back Dark, compact and the switch from before the FIRST reset.
    #[cfg(feature = "settings")]
    #[test]
    fn a_second_reset_keeps_the_first_undo() {
        use crate::settings_sync::Local;
        let mut l = Local::new("ada");
        l.fetched(&serde_json::json!({"scheme": {"v": "dark", "t": 10}, "compact": {"v": true, "t": 11}})).unwrap();
        set_only_here(true);
        save(Scheme::Light);
        let mut w = ResetWait::default();
        let l = std::cell::RefCell::new(l);
        assert_eq!(w.reset(1_000, || reset_with("ada", || l.borrow_mut().reset(20))), Ok(true));
        w.tick(1_200, Some("ada"), true);
        let mut ran = false;
        assert_eq!(
            w.reset(1_300, || {
                ran = true;
                reset_with("ada", || l.borrow_mut().reset(21))
            }),
            Ok(false)
        );
        assert!(!ran, "the second click resets nothing again");
        let u = w.take(2_000, Some("ada"), true).expect("the first reset's Undo is still waiting");
        assert!(u.only_here && u.here == Scheme::Light, "the record is the first reset's: {u:?}");
        let shown = undo_with(&u, |o, b| l.borrow_mut().undo_reset(o, b, 30), || l.borrow().raw("scheme")).unwrap();
        assert_eq!(l.borrow().get("scheme"), Some(serde_json::json!("dark")));
        assert_eq!(l.borrow().get("compact"), Some(serde_json::json!(true)));
        assert!(only_here() && shown == Scheme::Light && load() == Scheme::Light, "the switch and this computer's scheme come back");
        set_only_here(false);
    }

    /// Review r1 S1: the Undo record ends with its 8 s snackbar (or when another one replaces
    /// it) and on sign-out or someone else signing in; another snackbar's Undo never reaches it.
    #[cfg(feature = "settings")]
    #[test]
    fn a_reset_undo_ends_with_its_snackbar_and_its_person() {
        let rec = || Ok(ResetUndo { owner: "ada".into(), before: serde_json::Map::new(), only_here: false, here: Scheme::Dark });
        let mut w = ResetWait::default();
        w.reset(0, rec).unwrap();
        assert!(w.take(500, Some("ada"), false).is_none(), "another snackbar's Undo ignores the reset");
        w.reset(0, rec).unwrap();
        assert!(w.take(RESET_UNDO_MS, Some("ada"), true).is_none(), "8 s later the Undo is gone");
        w.reset(0, rec).unwrap();
        w.tick(100, None, true);
        assert!(w.waiting().is_none(), "sign-out ends it");
        w.reset(0, rec).unwrap();
        assert!(w.take(100, Some("bob"), true).is_none(), "someone else signed in: no Undo");
        w.reset(0, rec).unwrap();
        assert!(w.take(RESET_UNDO_MS - 1, Some("ada"), true).is_some(), "inside 8 s the reset's own Undo works");
    }

    /// Browser run k142s3d: in Drive the share dialog draws the message bar BEFORE Settings, so
    /// clicking Undo had already taken the message down when Settings asked "is the reset's
    /// message still showing?", the record ended, and Undo did nothing. Same frame order here.
    #[cfg(all(feature = "settings", feature = "egui"))]
    #[test]
    fn the_reset_undo_works_when_the_bar_is_drawn_first_elsewhere() {
        use egui_kittest::kittest::Queryable;
        use std::cell::RefCell;
        use std::rc::Rc;
        let rec = ResetUndo { owner: "ada".into(), before: serde_json::Map::new(), only_here: true, here: Scheme::Light };
        let wait = Rc::new(RefCell::new(ResetWait::default()));
        let got = Rc::new(RefCell::new(None::<ResetUndo>));
        let (w, g) = (wait.clone(), got.clone());
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 600.0)).build_ui(move |ui| {
            let ctx = ui.ctx().clone();
            ui.label("Drive");
            // Drive: share.ui draws the bar first, then the Settings window runs.
            crate::ui::message_bar::show(&ctx, &crate::ui::Look::LIGHT);
            if let Some(u) = reset_frame(&mut w.borrow_mut(), &ctx, 1_000, Some("ada")) {
                *g.borrow_mut() = Some(u);
            }
        });
        wait.borrow_mut().reset(0, || Ok(rec.clone())).unwrap();
        say_reset(&h.ctx, "Settings reset to the defaults.");
        h.run();
        assert!(wait.borrow().waiting().is_some(), "the record waits while its message shows");
        h.get_by_label("Undo").click();
        h.run();
        assert_eq!(got.borrow().as_ref().map(|u| u.here), Some(Scheme::Light), "the reset's Undo reaches its record");
        // Another snackbar's Undo (Folders) never reaches the reset's record.
        wait.borrow_mut().reset(0, || Ok(rec.clone())).unwrap();
        *got.borrow_mut() = None;
        crate::ui::message_bar::say(&h.ctx, "snackbar", "Folder removed.", Some("Undo"));
        h.run();
        assert!(wait.borrow().waiting().is_none(), "another message replaced the reset's: its Undo ended");
        h.get_by_label("Undo").click();
        h.run();
        assert!(got.borrow().is_none(), "Folders' Undo does not undo the reset");
    }

    /// Review r1 S2 (James: off = this computer follows the account again): turning the switch
    /// off shows the account's scheme and Save sends nothing of this computer's.
    #[cfg(feature = "settings")]
    #[test]
    fn turning_only_here_off_follows_the_account_and_sends_nothing() {
        set_only_here(true);
        save(Scheme::Dark);
        let mut d = SchemeDraft::default();
        d.picked(Scheme::Dark);
        set_only_here(false);
        assert_eq!(d.switched(false, Some(&serde_json::json!("light"))), Some(Scheme::Light));
        assert_eq!(load(), Scheme::Light, "this computer now shows the account's choice");
        assert_eq!(d.to_send(), None, "this computer's Dark is never sent");
        let mut d = SchemeDraft::default();
        set_only_here(true);
        set_only_here(false);
        assert_eq!(d.switched(false, None), Some(Scheme::System), "an account that never chose is Match system");
        assert_eq!(d.to_send(), None);
        d.picked(Scheme::Dark);
        assert_eq!(d.to_send(), Some(Scheme::Dark), "a pick made while off is the account's");
    }
}
