//! Whose page this is (card 424). A sign-in ends while someone types, somebody else signs in on
//! the same browser, and the page's next save goes out with the other person's cookie. So every
//! page tells the server whose it is with each request that writes ([`HEADER`]), and the server
//! refuses the ones sent under somebody else's sign-in ([`STATUS`], [`refused`]).
//!
//! The page learns it from the first reply that names the person ([`PERSON`]): the very replies it
//! is made of. It stays the same until the page is loaded again (signing in or out loads it again).
//! [`install`] wraps the browser's `fetch` once at start, so every request of every app carries it,
//! whichever helper sent it. A live sheet's WebSocket cannot carry a header: it sends [`current`].

/// On a request: the username of the person the page was loaded for.
pub const HEADER: &str = "x-starbase-page-person";
/// On a reply (never one the browser may keep): the username the server answered.
pub const PERSON: &str = "x-starbase-person";
/// The refusal's status: none of the ones the apps read as signed out (401), no access (403, 404),
/// a conflict (409) or offline (502-504), so the text is kept as after any failed save.
pub const STATUS: u16 = 422;

/// Whether a reply answered somebody else than the page's person (`said`: its [`PERSON`]). What it says
/// about that person (their role, "no access") is not about this page's.
pub fn for_other(said: Option<&str>, page: Option<&str>) -> bool {
    matches!((said, page), (Some(said), Some(page)) if said != page)
}

/// The refusal in words. `now`: who is signed in; `page`: whose page it is, if known; `saves`: the
/// request carried something typed or made here, which must stay on the page.
pub fn refused(now: &str, page: Option<&str>, saves: bool) -> String {
    let (whose, who) = page.map_or(("someone else", "them"), |p| (p, p));
    let what = if saves {
        format!("sign in as {who} to save it, or reload the page to go on as {now} without it")
    } else {
        format!("reload it to go on as {now}, or sign in as {who}")
    };
    format!("You're signed in as {now} now. This page belongs to {whose}: {what}.")
}

/// The first person a reply names is the one the page was loaded for. Later replies (somebody else is
/// signed in by then) never change it: what is on screen is still the first one's.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn learn(page: &mut Option<String>, said: String) {
    page.get_or_insert(said);
}

/// Whether a request to `url` gets the header: one that writes, to this site (`origin`) only.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn marks(method: &str, url: &str, origin: &str) -> bool {
    !matches!(method, "GET" | "HEAD" | "OPTIONS") && !origin.is_empty() && url.strip_prefix(origin).is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(target_arch = "wasm32")]
pub use web::{answered_other, current, install, other};

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;

    use wasm_bindgen::{JsCast as _, JsValue, closure::Closure};

    thread_local! {
        static PAGE: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    /// Whose page this is, once a reply has said it.
    pub fn current() -> Option<String> {
        PAGE.with(|p| p.borrow().clone())
    }

    /// [`super::for_other`] for a reply this page got.
    pub fn answered_other(headers: &web_sys::Headers) -> bool {
        super::for_other(headers.get(super::PERSON).ok().flatten().as_deref(), current().as_deref())
    }

    /// What is said when a reply answered somebody else than the page's person; `None`: it is their own.
    pub fn other(headers: &web_sys::Headers) -> Option<String> {
        let said = headers.get(super::PERSON).ok().flatten()?;
        let page = current();
        super::for_other(Some(&said), page.as_deref()).then(|| super::refused(&said, page.as_deref(), false))
    }

    /// Wraps `window.fetch`. Call once, before the page's first request.
    pub fn install() {
        if let Err(e) = wrap() {
            log::error!("this page can't say whose it is: {e:?}");
        }
    }

    fn wrap() -> Result<(), JsValue> {
        let w = web_sys::window().ok_or("no window")?;
        let origin = w.location().origin()?;
        let fetch: js_sys::Function = js_sys::Reflect::get(&w, &"fetch".into())?.dyn_into()?;
        // Runs before the app sees the reply, so whatever it sends next is marked.
        let learn = Closure::<dyn Fn(JsValue) -> JsValue>::new(|reply: JsValue| {
            if let Some(r) = reply.dyn_ref::<web_sys::Response>()
                && let Ok(Some(name)) = r.headers().get(super::PERSON)
            {
                PAGE.with(|p| super::learn(&mut p.borrow_mut(), name));
            }
            reply
        })
        .into_js_value();
        let window: JsValue = w.clone().into();
        let wrapped = Closure::<dyn Fn(JsValue, JsValue) -> JsValue>::new(move |input: JsValue, init: JsValue| {
            // The apps send `Request`s; an address with options is made into one.
            let made = input.as_string().filter(|_| init.is_object());
            let made = made.and_then(|url| web_sys::Request::new_with_str_and_init(&url, init.unchecked_ref()).ok());
            let (input, init) = made.map_or((input, init), |r| (r.into(), JsValue::UNDEFINED));
            if let (Some(r), Some(name)) = (input.dyn_ref::<web_sys::Request>(), current())
                && super::marks(&r.method(), &r.url(), &origin)
                && let Err(e) = r.headers().set(super::HEADER, &name)
            {
                log::error!("a request can't say whose page it is from: {e:?}");
            }
            let sent = fetch.call2(&window, &input, &init).unwrap_or_else(|e| js_sys::Promise::reject(&e).into());
            js_sys::Reflect::get(&sent, &"then".into())
                .and_then(|t| t.dyn_into::<js_sys::Function>())
                .and_then(|then| then.call1(&sent, &learn))
                .unwrap_or(sent)
        });
        js_sys::Reflect::set(&w, &"fetch".into(), &wrapped.into_js_value())?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "page_person_tests.rs"]
mod tests;
