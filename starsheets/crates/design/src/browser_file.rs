//! The browser helpers around one open file that Docs and Slides share (card 349): addresses, the tab's
//! title, the server's reason, one request. The app's name is a parameter. A second copy in either app
//! fails `scripts/check-save-sharing.sh`.

#[cfg(target_arch = "wasm32")]
pub use web::{fetch, fetch_with, go_home, header, now, put_kept, query_param, set_title, sign_in_and_return, sign_out};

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

/// Why the server said no: its own words, else the bare status.
pub fn reason(code: u16, body: &[u8]) -> String {
    let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    v.get("error").and_then(|e| e.as_str()).map_or_else(|| format!("error {code}"), str::to_string)
}

/// Said after a Restore that found unsaved work. `copy`: what to call the copy
/// ([`crate::save_rules::copy_words`]).
pub fn restored_words(name: &str, copy: &str) -> String {
    format!("\"{name}\" was restored. Your changes from before that are kept as {copy}.")
}

#[cfg(target_arch = "wasm32")]
mod web {
    use super::{api, home_address, sign_in_address, title};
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
        Ok((resp.status(), resp.headers(), js_sys::Uint8Array::new(&buf).to_vec()))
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

    /// Account menu › Sign out, in place: the same server call as Drive (`POST api/logout`), then the
    /// provider's sign-out page or the sign-in form (card 155). When the server can't, the page stays and says so.
    /// `words_may_go`: the person was asked about what is half written, so the browser needn't ask again.
    pub fn sign_out(ctx: &egui::Context, words_may_go: bool) {
        thread_local!(static RUNS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
        if RUNS.replace(true) {
            return;
        }
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let answer = fetch("POST", &api("api/logout"), None, None).await;
            RUNS.set(false);
            let Some(body) = answer.ok().filter(|(status, ..)| (200..300).contains(status)).map(|(.., body)| body) else {
                crate::ui::message_bar::say_until_closed(&ctx, "sign out", "Could not sign out. Check the connection and try again.");
                return;
            };
            let url = serde_json::from_slice::<serde_json::Value>(&body).ok().and_then(|v| v["logout_url"].as_str().map(str::to_string));
            // This browser's copy of the account's settings goes too (card 142): a shared computer.
            crate::settings_sync::forget();
            if let Some(w) = web_sys::window() {
                if words_may_go {
                    crate::half_written::let_through_once();
                }
                let _ = w.location().set_href(&crate::account::signed_out_address(url.as_deref()));
            }
        });
    }
}
