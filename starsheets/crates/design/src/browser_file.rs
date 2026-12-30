//! The browser helpers around one open file that Docs and Slides share (card 349): addresses, the tab's
//! title, the server's reason, one request. The app's name is a parameter. A second copy in either app
//! fails `scripts/check-save-sharing.sh`.

#[cfg(target_arch = "wasm32")]
pub(crate) use web::ask_who;
#[cfg(target_arch = "wasm32")]
pub use web::{fetch, fetch_with, go_home, header, keep_copy, now, put_kept, query_param, set_title, sign_in_and_return, sign_out, sign_out_from};

use crate::save_rules::{copy_in_own_files, copy_words};
pub use crate::saved::{FOREIGN, said_yes};
pub use crate::settings_sync::tells_who;
pub use crate::ui::version_client::enc;

/// The server's address for `path` (`api/…`): each app sits in its own folder beside the home page.
pub fn api(path: &str) -> String {
    format!("../{path}")
}

/// The home screen (one folder up), at `folder` when given.
pub fn home_address(folder: &str) -> String {
    if folder.is_empty() { "../".to_string() } else { format!("../?dir={}", enc(folder)) }
}

/// The home screen's sign-in page, which comes back to `here` (this page's path and query).
pub fn sign_in_address(here: &str) -> String {
    format!("../?next={}", enc(here))
}

/// The tab's title for the file `name` in `app` ("Docs", "Slides"): without the file's ending.
pub fn title(name: &str, app: &str) -> String {
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    format!("{stem} - Starbase {app}")
}

/// Off the browser nobody is signed in; the tests read what was asked for.
#[cfg(not(target_arch = "wasm32"))]
pub fn sign_out(ctx: &egui::Context, agreed: crate::half_written::Agreed) {
    crate::half_written::agreed_to(agreed);
    if let Ok(agreed) = crate::half_written::signed_out(&crate::unsent::Browser, &crate::half_written::me(), false, "") {
        agreed.let_through_once();
    }
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("signed out"), true));
}

/// Refused as too large (413) without words of the server's own: mostly a proxy's limit.
pub const TOO_LARGE: &str = "too large for the server, or for a proxy in front of it";

/// Why the server said no: its own words, else the bare status.
pub fn reason(code: u16, body: &[u8]) -> String {
    let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    match v.get("error").and_then(|e| e.as_str()) {
        Some(own) => own.to_string(),
        None if code == 413 => TOO_LARGE.to_string(),
        None => format!("error {code}"),
    }
}

/// Whether the answer `body` has each of the fields `needs`: text that isn't empty, or a list.
pub fn names(body: &[u8], needs: &[&str]) -> bool {
    let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    needs.iter().all(|key| v[*key].is_array() || v[*key].as_str().is_some_and(|s| !s.is_empty()))
}

/// Whether the server itself gave this answer. Its "yes" always has the fields `needs`, its "not allowed" and
/// "not there" always the reason (`error`), since 0.1. A sign-in page or a gateway before the server has neither.
pub fn is_ours(code: u16, body: &[u8], needs: &[&str]) -> bool {
    match code {
        200..=299 => names(body, needs),
        403 | 404 => names(body, &["error"]),
        _ => true,
    }
}

/// An answer that is not the server's ([`is_ours`]) is a failed request like any other ([`FOREIGN`]):
/// nothing was stored, and nothing was refused for good.
pub fn checked<H>(answer: Result<(u16, H, Vec<u8>), String>, needs: &[&str]) -> Result<(u16, H, Vec<u8>), String> {
    answer.and_then(|r| if is_ours(r.0, &r.2, needs) { Ok(r) } else { Err(FOREIGN.to_string()) })
}

/// [`checked`] without the headers. `needs`: a file's `version`, a new file's `id`, the `etag` of Notes and Photos.
pub fn ours(answer: Result<(u16, Vec<u8>), String>, needs: &[&str]) -> Result<(u16, Vec<u8>), String> {
    checked(answer.map(|(code, body)| (code, (), body)), needs).map(|(code, (), body)| (code, body))
}

/// The answer to a request that changes something: a "yes" that isn't the server's ([`said_yes`]) is a failed
/// request ([`FOREIGN`]). Every such request of the pages goes through here, whatever its caller reads of the answer.
pub fn changed<H>(answer: Result<(u16, H, Vec<u8>), String>) -> Result<(u16, H, Vec<u8>), String> {
    answer.and_then(|r| if said_yes(r.0, &r.2) { Ok(r) } else { Err(FOREIGN.to_string()) })
}

/// Whether an answer to `api/files/ID/sharing` tells what this person may do (`you`). Else the app asks again.
pub fn tells_role(code: u16, body: &[u8]) -> bool {
    is_ours(code, body, &["you"])
}

/// What to say of a request the server gave no answer to; `what`: what did not happen.
pub fn no_answer(what: &str, why: &str) -> String {
    if why == FOREIGN { format!("{what}: {why}.") } else { format!("Couldn't reach the server: {why}") }
}

/// What `api/new` answered to the New popup: the new file's id and name, or the popup's words (`offline`: when
/// nothing answered).
pub fn new_file<H>(answer: Result<(u16, H, Vec<u8>), String>, offline: &str) -> Result<(String, String), String> {
    let (code, _, body) =
        checked(answer, &["id"]).map_err(|why| if why == FOREIGN { no_answer("No file made", &why) } else { offline.to_string() })?;
    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    let text = |key: &str| v[key].as_str().map(str::to_string);
    match text("id") {
        Some(id) if code < 300 => Ok((id, text("name").unwrap_or_default())),
        _ => Err(text("error").unwrap_or_else(|| format!("server said {code}"))),
    }
}

/// Whether a "yes" to reading a file is one: the server `named` it (X-File-Name), or it is an Office file.
pub fn is_a_file(named: bool, bytes: &[u8]) -> bool {
    named || bytes.starts_with(b"PK")
}

/// The answer to reading the file of the page's address, as it came: a "yes" that is no file ([`is_a_file`];
/// `named`: whether its headers name one) isn't the server's either.
pub fn read_answer<H>(answer: Result<(u16, H, Vec<u8>), String>, named: impl Fn(&H) -> bool) -> Result<(u16, H, Vec<u8>), String> {
    let answer = checked(answer, &[])?;
    if answer.0 == 200 && !is_a_file(named(&answer.1), &answer.2) { Err(FOREIGN.to_string()) } else { Ok(answer) }
}

/// Why a save was not taken: the server's reason, or why there is no answer.
pub fn said(answer: &Result<u16, String>, body: &[u8]) -> String {
    answer.as_ref().map_or_else(String::clone, |code| reason(*code, body))
}

/// Said after a Restore that found unsaved work. `copy`: what to call the copy
/// ([`crate::save_rules::copy_words`]).
pub fn restored_words(name: &str, copy: &str) -> String {
    format!("\"{name}\" was restored. Your changes from before that are kept as {copy}.")
}

/// A copy the server made.
#[derive(Debug, PartialEq)]
pub struct MadeCopy {
    pub id: String,
    /// The free name it got.
    pub name: String,
    /// What to call it ([`copy_words`]).
    pub words: String,
    pub body: Vec<u8>,
}

/// Has a copy called `name` made in `folder`, or in the person's own files when that is closed or gone.
/// `post` asks for it in a folder: status and body. `Err`: no answer; `Ok(Err)`: the server's reason.
pub async fn kept(folder: &str, name: &str, post: impl AsyncFn(&str) -> Result<(u16, Vec<u8>), String>) -> Result<Result<MadeCopy, String>, String> {
    let (mut code, mut body) = post(folder).await?;
    let refused = copy_in_own_files(code, folder);
    if refused {
        (code, body) = post("").await?;
    }
    if !matches!(code, 200 | 201) {
        return Ok(Err(reason(code, &body)));
    }
    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    // A sign-in page before the server may answer 200 too: only a copy with an id was made.
    let Some(id) = v["id"].as_str().filter(|id| !id.is_empty()) else { return Ok(Err("the answer names no file".into())) };
    let name = v["name"].as_str().unwrap_or(name).to_string();
    let words = copy_words(&name, refused, folder, v["folder"].as_str());
    Ok(Ok(MadeCopy { id: id.to_string(), name, words, body }))
}

/// Whether this is Starbase's own answer to who is signed in (`api/info`), not a Wi-Fi's sign-in page.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's"))]
pub(crate) fn answer_tells_who(status: u16, body: &[u8]) -> bool {
    status == 200 && serde_json::from_slice::<serde_json::Value>(body).is_ok_and(|v| tells_who(&v))
}

#[cfg(target_arch = "wasm32")]
mod web {
    use super::{MadeCopy, api, changed, enc, home_address, kept, sign_in_address, title};
    use std::future::Future;
    use std::task::Poll;
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen_futures::JsFuture;

    /// The page address's parameter `key`.
    pub fn query_param(key: &str) -> Option<String> {
        let search = web_sys::window()?.location().search().ok()?;
        web_sys::UrlSearchParams::new_with_str(&search).ok()?.get(key)
    }

    /// The browser's clock, in milliseconds.
    pub fn now() -> f64 {
        js_sys::Date::now()
    }

    /// Names the browser tab after the file ([`title`]).
    pub fn set_title(name: &str, app: &str) {
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            doc.set_title(&title(name, app));
        }
    }

    /// Not signed in: the home screen's sign-in page, then back to this file.
    pub fn sign_in_and_return() {
        if let Some(w) = web_sys::window() {
            let loc = w.location();
            let here = format!("{}{}", loc.pathname().unwrap_or_default(), loc.search().unwrap_or_default());
            let _ = loc.replace(&sign_in_address(&here));
        }
    }

    /// Leaves for the home screen ([`home_address`]).
    pub fn go_home(folder: &str) {
        if let Some(w) = web_sys::window() {
            let _ = w.location().set_href(&home_address(folder));
        }
    }

    /// An answer's header, when it says something.
    pub fn header(h: &web_sys::Headers, name: &str) -> Option<String> {
        h.get(name).ok().flatten().filter(|s| !s.is_empty())
    }

    /// One request to the server, with the page's sign-in cookie: (status, headers, body).
    pub async fn fetch(method: &str, url: &str, if_match: Option<&str>, body: Option<&[u8]>) -> Result<(u16, web_sys::Headers, Vec<u8>), String> {
        fetch_with(method, url, if_match, None, body).await
    }

    /// [`fetch`] with more headers (`extra`: name, value).
    pub async fn fetch_with(
        method: &str,
        url: &str,
        if_match: Option<&str>,
        extra: impl IntoIterator<Item = (&str, &str)>,
        body: Option<&[u8]>,
    ) -> Result<(u16, web_sys::Headers, Vec<u8>), String> {
        let init = web_sys::RequestInit::new();
        init.set_method(method);
        init.set_credentials(web_sys::RequestCredentials::SameOrigin);
        let headers = web_sys::Headers::new().map_err(|e| format!("{e:?}"))?;
        if let Some(v) = if_match.filter(|v| !v.is_empty()) {
            headers.set("If-Match", v).map_err(|e| format!("{e:?}"))?;
        }
        for (name, value) in extra {
            headers.set(name, value).map_err(|e| format!("{e:?}"))?;
        }
        init.set_headers(&headers);
        if let Some(b) = body {
            let array = js_sys::Uint8Array::from(b);
            init.set_body(&array.into());
        }
        let resp = send(url, &init).await?;
        let buf = JsFuture::from(resp.array_buffer().map_err(|e| format!("{e:?}"))?).await.map_err(|e| format!("{e:?}"))?;
        let answer = Ok((resp.status(), resp.headers(), js_sys::Uint8Array::new(&buf).to_vec()));
        if method == "GET" { answer } else { changed(answer) }
    }

    /// The one way Docs and Slides make a copy of what is on the page ([`kept`]).
    pub async fn keep_copy(folder: &str, name: &str, bytes: &[u8]) -> Result<Result<MadeCopy, String>, String> {
        let url = |folder: &str| api(&format!("api/files?folder={}&name={}", enc(folder), enc(name)));
        kept(folder, name, async |folder: &str| fetch("POST", &url(folder), None, Some(bytes)).await.map(|(code, _, body)| (code, body))).await
    }

    /// A preview picture's PUT: the answer's status. While the page is being left (`leaving`)
    /// `keepalive` lets the browser finish it, but Chromium then refuses more than 64 KB, and most
    /// pictures are larger. A refused one goes as an ordinary request: the page may only be hidden.
    pub async fn put_kept(url: &str, png: &[u8], leaving: bool) -> Result<u16, String> {
        let put = |keepalive: bool| {
            let init = web_sys::RequestInit::new();
            init.set_method("PUT");
            init.set_credentials(web_sys::RequestCredentials::SameOrigin);
            if keepalive {
                let _ = js_sys::Reflect::set(&init, &"keepalive".into(), &true.into());
            }
            init.set_body(&js_sys::Uint8Array::from(png).into());
            init
        };
        if leaving && let Ok(answer) = send(url, &put(true)).await {
            return Ok(answer.status());
        }
        Ok(send(url, &put(false)).await?.status())
    }

    async fn send(url: &str, init: &web_sys::RequestInit) -> Result<web_sys::Response, String> {
        let req = web_sys::Request::new_with_str_and_init(url, init).map_err(|e| format!("{e:?}"))?;
        let window = web_sys::window().ok_or("no window")?;
        let resp = JsFuture::from(window.fetch_with_request(&req)).await.map_err(|_| "the network request failed".to_string())?;
        Ok(resp.dyn_into().map_err(|_| "bad reply")?)
    }

    /// What `work` gives, or nothing when it takes longer than `ms`.
    async fn in_time<T>(work: impl Future<Output = T>, ms: i32) -> Option<T> {
        let late = js_sys::Promise::new(&mut |done, _| {
            if let Some(w) = web_sys::window() {
                let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms);
            }
        });
        let (mut work, mut late) = (std::pin::pin!(work), std::pin::pin!(JsFuture::from(late)));
        std::future::poll_fn(|cx| match work.as_mut().poll(cx) {
            Poll::Pending => late.as_mut().poll(cx).map(|_| None),
            Poll::Ready(done) => Poll::Ready(Some(done)),
        })
        .await
    }

    /// Who is signed in now ([`crate::half_written::Refused`]).
    pub(crate) fn ask_who(ctx: &egui::Context, home: &str, number: u64) {
        use crate::half_written::{SignedIn, answered};
        let (ctx, address) = (ctx.clone(), format!("{home}api/info"));
        wasm_bindgen_futures::spawn_local(async move {
            let who = match in_time(fetch("GET", &address, None, None), 15_000).await {
                Some(Ok((status, said, body))) if super::answer_tells_who(status, &body) => {
                    crate::page_person::other(&said).map_or(SignedIn::Own, SignedIn::Other)
                }
                _ => SignedIn::Unknown,
            };
            answered(number, who);
            ctx.request_repaint();
        });
    }

    /// Account menu › Sign out, in place: the same server call as Drive (`POST api/logout`), then the
    /// provider's sign-out page or the sign-in form (card 155). When the server can't, the page stays and says so.
    pub fn sign_out(ctx: &egui::Context, agreed: crate::half_written::Agreed) {
        sign_out_from(ctx, agreed, "../", || {});
    }

    /// `home`: the way from this page to the home page; "" is the home page itself, which starts again where it is.
    /// `leaving`: called just before the page goes.
    ///
    /// A server that says nothing for 15 s counts as one that can't, so that Sign out can be chosen again. When it
    /// does say yes after that, the person is signed out all the same, and the page goes then, unless they chose to
    /// stay meanwhile or a document's changes weren't sent. What was agreed to be deleted goes only after a yes in time, and the page only when it is gone.
    pub fn sign_out_from(ctx: &egui::Context, agreed: crate::half_written::Agreed, home: &'static str, leaving: fn()) {
        use crate::half_written::{BAR, ONLY_HERE, agreed_to, me, refused, signed_out, still_here};
        use crate::ui::message_bar::{clear, say_until_closed};
        use crate::unsent::Browser;
        thread_local! {
            static RUNS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
            /// The provider's sign-out page. Only the first yes tells it, and the page can stay after that.
            static PROVIDER: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
        }
        agreed_to(agreed);
        if RUNS.replace(true) {
            return;
        }
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let could_not = || say_until_closed(&ctx, BAR, &crate::half_written::could_not(&Browser, &me()));
            let asks = AskBeforeLeaving::new();
            say_until_closed(&ctx, BAR, "Signing out…");
            let address = format!("{home}api/logout");
            let mut work = std::pin::pin!(fetch("POST", &address, None, None));
            let soon = in_time(work.as_mut(), 15_000).await;
            RUNS.set(false);
            drop(asks);
            let late = soon.is_none();
            let answer = match soon {
                Some(answer) => answer,
                None => {
                    could_not();
                    work.await
                }
            };
            // Somebody else is signed in by now, and their session is not this page's to end.
            if let Ok((crate::page_person::STATUS, _, body)) = &answer {
                refused();
                let why = super::reason(crate::page_person::STATUS, body);
                return say_until_closed(&ctx, BAR, &format!("{why}{}", still_here(&Browser, &me())));
            }
            // A Wi-Fi's own sign-in page answers 200 too: only the server's own yes counts.
            let body = answer.ok().filter(|(status, ..)| (200..300).contains(status)).map(|(.., body)| body);
            let yes = body.and_then(|body| serde_json::from_slice::<serde_json::Value>(&body).ok()).filter(|v| v["ok"] == true);
            let Some(yes) = yes else {
                if !late {
                    could_not();
                }
                return;
            };
            if let Some(url) = yes["logout_url"].as_str() {
                PROVIDER.set(Some(url.to_string()));
            }
            // For the sign-in page, which reads it once (app/index.html).
            if let Some(note) = yes["note"].as_str()
                && let Some(s) = web_sys::window().and_then(|w| w.session_storage().ok().flatten())
            {
                let _ = s.set_item("starbase_signed_out", note);
            }
            // This browser's copy of the account's settings goes too (card 142): a shared computer.
            crate::settings_sync::forget();
            clear(&ctx, BAR);
            let Some(w) = web_sys::window() else { return };
            let done = signed_out(&Browser, &me(), crate::page_person::somebody_else().is_some(), &crate::browser::visit_id());
            // The browser tells only the other tabs that something was deleted.
            if let Ok(e) = web_sys::Event::new("storage") {
                let _ = w.dispatch_event(&e);
            }
            let agreed = match done {
                Ok(agreed) => agreed,
                Err(why) => return say_until_closed(&ctx, BAR, &why),
            };
            leaving();
            // The browser asks when something was typed after the yes.
            agreed.let_through_once();
            let _ = match crate::account::provider_address(PROVIDER.take().as_deref()) {
                Some(url) => w.location().set_href(url),
                None if home.is_empty() => w.location().reload(),
                None => w.location().set_href(home),
            };
            // Still here: they chose to stay, or the next page is slow (then there is nothing to say).
            let _ = in_time(std::future::pending::<()>(), 3_000).await;
            if !crate::half_written::asked_again() {
                return;
            }
            say_until_closed(&ctx, BAR, ONLY_HERE);
        });
    }

    /// The browser asks before the page is left, as long as this lives and something may be deleted at the answer.
    struct AskBeforeLeaving(wasm_bindgen::closure::Closure<dyn Fn(web_sys::Event)>);

    impl AskBeforeLeaving {
        fn new() -> Self {
            let asks = wasm_bindgen::closure::Closure::<dyn Fn(web_sys::Event)>::new(|e: web_sys::Event| {
                if crate::half_written::deletes() {
                    e.prevent_default();
                    // Older browsers look at this.
                    let _ = js_sys::Reflect::set(&e, &"returnValue".into(), &"leave?".into());
                }
            });
            if let Some(w) = web_sys::window() {
                let _ = w.add_event_listener_with_callback("beforeunload", asks.as_ref().unchecked_ref());
            }
            Self(asks)
        }
    }

    impl Drop for AskBeforeLeaving {
        fn drop(&mut self) {
            if let Some(w) = web_sys::window() {
                let _ = w.remove_event_listener_with_callback("beforeunload", self.0.as_ref().unchecked_ref());
            }
        }
    }
}
