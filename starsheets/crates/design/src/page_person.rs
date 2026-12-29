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
/// On a reply, always with [`PERSON`]: that person's own account id, which stays the
/// same for as long as the account is there.
pub const ACCOUNT: &str = "x-starbase-account";
/// On a request, with [`HEADER`]: the id of the account the page was loaded for, when it knows it.
pub const PAGE_ACCOUNT: &str = "x-starbase-page-account";
/// The refusal's status: none of the ones the apps read as signed out (401), no access (403, 404),
/// a conflict (409) or offline (502-504), so the text is kept as after any failed save.
pub const STATUS: u16 = 422;

/// Who a page was loaded for, or who a reply answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub username: String,
    /// The account's id; `None` = the server did not say it (an older one).
    pub account: Option<String>,
}

/// Whether a reply answered somebody else than the page's person (`said`: its [`PERSON`] and [`ACCOUNT`]).
/// What it says about that person (their role, "no access") is not about this page's.
pub fn for_other(said: Option<&Person>, page: Option<&Person>) -> bool {
    let (Some(said), Some(page)) = (said, page) else { return false };
    said.username != page.username || matches!((&said.account, &page.account), (Some(a), Some(b)) if a != b)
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
pub(crate) fn learn(page: &mut Option<Person>, said: Person) {
    page.get_or_insert(said);
}

/// Whom the server knows now, after a reply: the one it names, nobody once it says "please sign in". So the page of
/// one person isn't held up for good by another who has left.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn heard(last: &mut Option<Person>, status: u16, said: Option<&Person>) {
    if said.is_some() || status == 401 {
        *last = said.cloned();
    }
}

/// Whether a request to `url` gets the header: to this site (`origin`) only, one that writes or one for the
/// person's unfinished uploads (the page asks for them again long after it was opened: card 701).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn marks(method: &str, url: &str, origin: &str) -> bool {
    let Some(path) = url.strip_prefix(origin).filter(|rest| !origin.is_empty() && rest.starts_with('/')) else { return false };
    let uploads = path.split('?').next() == Some("/api/files/uploads");
    !matches!(method, "GET" | "HEAD" | "OPTIONS") || (method == "GET" && uploads)
}

#[cfg(target_arch = "wasm32")]
pub use web::{account, answered_other, current, install, other, somebody_else, somebody_else_once};

/// Off the browser no reply names anybody.
#[cfg(not(target_arch = "wasm32"))]
pub fn somebody_else() -> Option<String> {
    None
}
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn somebody_else_once() -> Option<String> {
    None
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;

    use wasm_bindgen::{JsCast as _, JsValue, closure::Closure};

    thread_local! {
        static PAGE: RefCell<Option<super::Person>> = const { RefCell::new(None) };
        /// Whom the last replies answered ([`super::heard`]).
        static LAST: RefCell<Option<super::Person>> = const { RefCell::new(None) };
    }

    fn page() -> Option<super::Person> {
        PAGE.with(|p| p.borrow().clone())
    }

    /// Whose page this is (the username), once a reply has said it.
    pub fn current() -> Option<String> {
        page().map(|p| p.username)
    }

    /// The id of the account this page was loaded for. `None` = nobody is signed in, or the server did
    /// not say it: what is kept for an account then has no place, and the username is none.
    pub fn account() -> Option<String> {
        page()?.account
    }

    fn said(headers: &web_sys::Headers) -> Option<super::Person> {
        let get = |name: &str| headers.get(name).ok().flatten().filter(|v| !v.is_empty());
        Some(super::Person { username: get(super::PERSON)?, account: get(super::ACCOUNT) })
    }

    /// [`super::for_other`] for a reply this page got.
    pub fn answered_other(headers: &web_sys::Headers) -> bool {
        super::for_other(said(headers).as_ref(), page().as_ref())
    }

    /// What is said when a reply answered somebody else than the page's person; `None`: it is their own.
    pub fn other(headers: &web_sys::Headers) -> Option<String> {
        words(said(headers)?)
    }

    /// The same for the last reply that named a person: somebody else is signed in now.
    pub fn somebody_else() -> Option<String> {
        words(LAST.with(|l| l.borrow().clone())?)
    }

    /// The same, said once: they may have left since, which a page that asks for nothing never hears. Until a
    /// reply names them again it is the server that refuses ([`super::STATUS`]).
    pub fn somebody_else_once() -> Option<String> {
        words(LAST.take()?)
    }

    fn words(said: super::Person) -> Option<String> {
        let page = page()?;
        let named = Some(page.username.as_str()).filter(|n| *n != said.username);
        super::for_other(Some(&said), Some(&page)).then(|| super::refused(&said.username, named, false))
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
            if let Some(r) = reply.dyn_ref::<web_sys::Response>() {
                let person = said(&r.headers());
                LAST.with(|l| super::heard(&mut l.borrow_mut(), r.status(), person.as_ref()));
                if let Some(person) = person {
                    PAGE.with(|p| super::learn(&mut p.borrow_mut(), person));
                }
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
            if let (Some(r), Some(page)) = (input.dyn_ref::<web_sys::Request>(), page())
                && super::marks(&r.method(), &r.url(), &origin)
            {
                let account = page.account.map_or(Ok(()), |id| r.headers().set(super::PAGE_ACCOUNT, &id));
                if let Err(e) = r.headers().set(super::HEADER, &page.username).and(account) {
                    log::error!("a request can't say whose page it is from: {e:?}");
                }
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
