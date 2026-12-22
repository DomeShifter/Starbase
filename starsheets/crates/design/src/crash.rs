//! Card 403: a crashed page says so. When an app stops for good it can no longer draw anything, so
//! the message is plain page elements over the whole page: two short sentences and Reload.
//!
//! Only a real crash counts, never time passing: a slow page, a sleeping computer and a hidden tab
//! all look the same to a clock, so nothing here measures how long the app has been quiet. Two
//! things stop an app for good:
//! - a panic: eframe's panic hook notes it, and eframe never calls the app again;
//! - a stop without a panic (out of memory): the browser reports an error, and the app stays locked
//!   in the frame it was in, so eframe hands it no more events. Both must be true: an error alone
//!   may leave the app running, and an app can be busy without any error.

use crate::deep_space::{DARK, LIGHT};

/// What the page says.
pub const MESSAGE: &str = "Starbase stopped working. Changes that were not saved yet may be lost.";
/// The one button.
pub const RELOAD: &str = "Reload";

/// What one look at the app found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// eframe's panic hook ran: from then on it never calls the app again.
    pub panicked: bool,
    /// The browser reported an error on this page since the last look.
    pub error: bool,
    /// Whether the app takes events (`None` = it has not started yet, or cannot be asked).
    pub answers: Option<bool>,
}

/// How often drawing the message is tried (one try per look) before giving up.
const TRIES: u8 = 10;

/// Decides when the message appears: at the first look that finds a crash, and only once. A drawing
/// that failed (the browser may be out of memory too) is tried again at the next looks.
#[derive(Debug, Default)]
pub struct Watch {
    /// Kept, because the browser reports an error only once.
    crashed: bool,
    tries: u8,
    drawn: bool,
}

impl Watch {
    /// Whether to draw the message now; [`Self::drawn`] says that it worked.
    pub fn look(&mut self, seen: Look) -> bool {
        self.crashed |= seen.panicked || (seen.error && seen.answers == Some(false));
        if !self.crashed || self.drawn || self.tries == TRIES {
            return false;
        }
        self.tries += 1; // counted first: a try can end in the middle
        true
    }

    /// The message is on the page: never again.
    pub fn drawn(&mut self) {
        self.drawn = true;
    }
}

/// The message as page elements, in the house colours: the page's ground, the text in the middle,
/// one main button under it. The font is the sign-in page's file (one copy for all apps, by its full
/// path as `/spell` is); if it cannot be fetched, the browser's own font shows the words.
pub fn html(dark: bool) -> String {
    let p = if dark { DARK } else { LIGHT };
    let (bg, text, fill, on, hover, pressed, focus) = (p.bg, p.text, p.fill, p.on, p.hover, p.pressed, p.focus);
    let font = "'SS Roboto',Roboto,system-ui,sans-serif";
    format!(
        "<style>\
         @font-face{{font-family:'SS Roboto';src:url('/Roboto-Regular.ttf');font-display:swap}}\
         #sb-crash{{position:fixed;inset:0;z-index:2147483647;box-sizing:border-box;padding:24px;display:flex;flex-direction:column;\
         align-items:center;justify-content:center;gap:24px;overflow:auto;cursor:default;background:#{bg:06X};color:#{text:06X};\
         font:16px/24px {font};text-align:center}}\
         #sb-crash p{{margin:0;max-width:400px;text-wrap:balance}}\
         #sb-crash button{{height:36px;min-width:88px;padding:0 24px;border:0;border-radius:18px;cursor:pointer;\
         background:#{fill:06X};color:#{on:06X};font:500 14px {font}}}\
         #sb-crash button:hover{{background:#{hover:06X}}}\
         #sb-crash button:active{{background:#{pressed:06X}}}\
         #sb-crash button:focus-visible{{outline:2px solid #{focus:06X};outline-offset:2px}}\
         </style><p>{MESSAGE}</p><button id=\"sb-crash-reload\" type=\"button\">{RELOAD}</button>"
    )
}

#[cfg(all(target_arch = "wasm32", feature = "egui"))]
pub use web::install_test;
#[cfg(target_arch = "wasm32")]
pub use web::{Page, reloading, watch};

/// The browser half: the timer, the question to the app, the elements.
#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::closure::Closure;

    use super::{Look, Watch, html};

    /// How often the page looks (a hidden tab's timers are slower; it then says so a little later).
    const LOOK_MS: i32 = 1000;
    const ASK: &str = "starbase-crash-ask";

    /// A private event the app hears only while it can still be called.
    struct Ask {
        target: web_sys::EventTarget,
        heard: Rc<Cell<bool>>,
    }

    impl Ask {
        /// Sent and answered within this call: nothing here waits. `None` = it could not be sent.
        fn answers(&self) -> Option<bool> {
            self.heard.set(false);
            self.target.dispatch_event(&web_sys::Event::new(ASK).ok()?).ok()?;
            Some(self.heard.get())
        }
    }

    /// A page being watched.
    pub struct Page {
        ask: Rc<RefCell<Option<Ask>>>,
    }

    impl Page {
        /// The app is up: from now on it can also be asked. `listen` adds a listener through eframe's
        /// runner (which skips it once the app is locked or gone) and says whether that worked.
        pub fn started(&self, listen: impl FnOnce(&web_sys::EventTarget, &'static str, Box<dyn FnMut()>) -> bool) {
            let Ok(target) = web_sys::EventTarget::new() else { return };
            let heard = Rc::new(Cell::new(false));
            let hears = heard.clone();
            if listen(&target, ASK, Box::new(move || hears.set(true))) {
                *self.ask.borrow_mut() = Some(Ask { target, heard });
            }
        }
    }

    /// Watches the page from before the app starts (it can crash while starting too).
    pub fn watch(panicked: impl Fn() -> bool + 'static) -> Page {
        let ask: Rc<RefCell<Option<Ask>>> = Rc::default();
        let page = Page { ask: ask.clone() };
        let Some(window) = web_sys::window() else { return page };
        let error = Rc::new(Cell::new(false));
        let on_error = {
            let error = error.clone();
            Closure::<dyn FnMut()>::new(move || error.set(true))
        };
        let mut watch = Watch::default();
        let look = Closure::<dyn FnMut()>::new(move || {
            let error = error.take();
            let answers = if error { ask.borrow().as_ref().and_then(Ask::answers) } else { None };
            if watch.look(Look { panicked: panicked(), error, answers }) && show().is_some() {
                watch.drawn();
            }
        });
        let _ = window.add_event_listener_with_callback("error", on_error.as_ref().unchecked_ref());
        if let Err(e) = window.set_interval_with_callback_and_timeout_and_arguments_0(look.as_ref().unchecked_ref(), LOOK_MS) {
            log::error!("a crash would not be shown: {e:?}");
        }
        // Both live as long as the page.
        on_error.forget();
        look.forget();
        page
    }

    thread_local! {
        static RELOADING: Cell<bool> = const { Cell::new(false) };
    }

    /// Whether the message's Reload was clicked. The apps' unsaved-changes guards then let the page go:
    /// the message already said what may be lost, so the browser does not ask "Leave site?" on top.
    pub fn reloading() -> bool {
        RELOADING.get()
    }

    /// Puts the message on the page, whole or not at all (`None`).
    fn show() -> Option<()> {
        let window = web_sys::window()?;
        let document = window.document()?;
        let body = document.body()?;
        let cover = document.create_element("div").ok()?;
        let system_dark = window.match_media("(prefers-color-scheme: dark)").ok().flatten().is_some_and(|m| m.matches());
        cover.set_id("sb-crash");
        cover.set_inner_html(&html(crate::scheme::load().is_dark(system_dark)));
        let button = cover.query_selector("button").ok()??;
        let reload = Closure::<dyn FnMut()>::new(|| {
            let Some(window) = web_sys::window() else { return };
            RELOADING.set(true);
            // Sheets' page has a guard of its own (index.html).
            let _ = js_sys::Reflect::set(&window, &"__sbReloading".into(), &true.into());
            let _ = window.location().reload();
        });
        button.add_event_listener_with_callback("click", reload.as_ref().unchecked_ref()).ok()?;
        body.append_child(&cover).ok()?;
        reload.forget();
        Some(())
    }

    #[cfg(feature = "egui")]
    thread_local! {
        static CRASH: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    /// The test hook's `crash(how)`: stops the app for real inside its next frame. `"panic"` is a
    /// failed check in our code, `"trap"` a stop without a panic, as running out of memory is.
    #[cfg(feature = "egui")]
    pub fn install_test(ctx: &egui::Context, hook: &js_sys::Object) {
        ctx.on_begin_pass(
            "test crash",
            std::sync::Arc::new(|_| match CRASH.take().as_deref() {
                Some("panic") => panic!("crash asked for by the test hook"),
                Some("trap") => core::arch::wasm32::unreachable(),
                _ => {}
            }),
        );
        let crash = {
            let ctx = ctx.clone();
            Closure::<dyn Fn(String)>::new(move |how: String| {
                CRASH.set(Some(how));
                ctx.request_repaint();
            })
        };
        if let Err(e) = js_sys::Reflect::set(hook, &"crash".into(), crash.as_ref()) {
            log::warn!("test hook: cannot set crash: {e:?}");
        }
        crash.forget();
    }
}
