//! Drive pieces every app shares (spAB step B): the link that opens one of Drive's account
//! windows (`?ss_account=settings`), and "Move to bin": the file goes to the Bin, then the page
//! goes to Drive. Sheets (which is Drive) reads the link; Docs builds it. Both apps move a file
//! to the Bin through [`move_to_bin_then_go`], and Drive says so with an Undo ([`Binned`], card 639).
//! Off the browser the calls do nothing.

/// The address parameter naming an account window to open when Drive loads.
pub const ACCOUNT_PARAM: &str = "ss_account";

/// The account windows another page may open through the address: "Your profile" (after
/// confirming who you are at the sign-in service) and Settings, on its first section or another.
pub const ACCOUNT_PAGES: &[&str] = &["profile", "settings", "photos-settings", "folders", "backups"];

/// `base` with `ss_account=<page>` added (`?` or `&` as needed): opens that account window when
/// Drive loads. `base` is Drive's address as the caller sees it (Docs: `../`).
pub fn account_link(base: &str, page: &str) -> String {
    let join = if base.contains('?') { '&' } else { '?' };
    format!("{base}{join}{ACCOUNT_PARAM}={page}")
}

/// Drive's Settings window, from a page whose Drive is at `base`.
pub fn settings_link(base: &str) -> String {
    account_link(base, "settings")
}

/// Drive's Settings window on the section with catalogue id `id` (Docs: a section it can't draw).
pub fn settings_section_link(base: &str, id: &str) -> String {
    let page = match id {
        "photos" => "photos-settings",
        "folders" => "folders",
        "backups" => "backups",
        _ => "settings",
    };
    account_link(base, page)
}

/// The account window an `ss_account` value asks for, when it is one another page may open.
pub fn account_page(value: Option<&str>) -> Option<&'static str> {
    let v = value?;
    ACCOUNT_PAGES.iter().find(|p| **p == v).copied()
}

/// Moves a file to the Bin (`DELETE file_url`, signed in by the page's own cookie), then goes to
/// `then_url`. `done` hears the answer first: `Ok` just before the page leaves (clear any
/// "unsaved changes" guard there), `Err` with the reason when the file stayed where it was.
pub fn move_to_bin_then_go(file_url: &str, then_url: &str, done: impl FnOnce(Result<(), String>) + 'static) {
    #[cfg(target_arch = "wasm32")]
    {
        let (file_url, then_url) = (file_url.to_string(), then_url.to_string());
        wasm_bindgen_futures::spawn_local(async move {
            match web::delete(&file_url).await {
                Ok(answer) => {
                    #[cfg(feature = "settings")]
                    web::leave(&Binned::from_answer(&file_url, &answer));
                    #[cfg(not(feature = "settings"))]
                    let _ = answer;
                    done(Ok(()));
                    if let Some(w) = web_sys::window() {
                        let _ = w.location().set_href(&then_url);
                    }
                }
                Err(e) => done(Err(e)),
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (file_url, then_url);
        done(Err("Move to bin needs a Starbase server".into()));
    }
}

/// A file an editor just moved to the bin: what Drive, the page that opens next, needs to say so and to put it
/// back with one click.
#[cfg(feature = "settings")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binned {
    pub id: String,
    /// Its name in the Bin; empty when the server didn't say, and then there is no way back from here.
    pub bin: String,
    /// Where it was, as this person sees it: "ada/Trips/Plan.xlsx".
    pub original: String,
    /// Whose Bin it went to.
    pub space: String,
}

#[cfg(feature = "settings")]
impl Binned {
    /// From the server's answer (`body`) to `DELETE file_url`.
    pub fn from_answer(file_url: &str, body: &str) -> Binned {
        let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
        let said = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        let id = file_url.rsplit('/').next().unwrap_or_default().to_string();
        Binned { id, bin: said("bin"), original: said("original"), space: said("space") }
    }

    /// What the message says.
    pub fn note(&self) -> String {
        let what = match self.original.rsplit('/').next().filter(|name| !name.is_empty()) {
            Some(name) => format!("\u{201c}{name}\u{201d} moved to"),
            None => "Moved to".into(),
        };
        if self.shared_alone() { format!("{what} its owner's bin. Only they can put it back.") } else { format!("{what} bin") }
    }

    /// Whether the server lets this person put it back: it must have said what it is called in the Bin.
    pub fn undoable(&self) -> bool {
        !self.bin.is_empty() && !self.shared_alone()
    }

    /// Somebody else's file, shared by itself (`~<id>/name`) and not through its folder: this person may not write
    /// in the folder it would go back to, so the server refuses.
    fn shared_alone(&self) -> bool {
        self.original.starts_with('~') && self.original.matches('/').count() == 1
    }

    /// As one page leaves it for the next, at `now` (milliseconds).
    pub fn leave(&self, now: f64) -> String {
        serde_json::json!({"at": now, "id": self.id, "bin": self.bin, "original": self.original, "space": self.space}).to_string()
    }

    /// What was left, unless that is too long ago: a page that never opened must not say it tomorrow.
    pub fn found(text: &str, now: f64) -> Option<Binned> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let age = now - v["at"].as_f64()?;
        let part = |k: &str| v[k].as_str().map(str::to_string);
        let b = Binned { id: part("id")?, bin: part("bin")?, original: part("original")?, space: part("space")? };
        (0.0..=60_000.0).contains(&age).then_some(b)
    }
}

/// What the page before this one, in this tab, moved to the bin. Given once.
#[cfg(all(feature = "settings", target_arch = "wasm32"))]
pub fn take_binned() -> Option<Binned> {
    web::take()
}

/// Goes to `url` (Drive's Settings, say). No-op off the browser.
pub fn go(url: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(w) = web_sys::window() {
        let _ = w.location().set_href(url);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = url;
}

/// Why a Move to bin failed, in words: the server's `{"error": …}` or the status code.
pub fn bin_reason(status: u16, body: &str) -> String {
    let said = body.split("\"error\"").nth(1).and_then(|r| r.split('"').nth(1)).filter(|s| !s.is_empty());
    match (status, said) {
        (_, Some(s)) => s.to_string(),
        (401, _) => "please sign in".into(),
        (403, _) => "you can't move this file".into(),
        (404, _) => "the file isn't there any more".into(),
        _ => format!("error {status}"),
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::JsCast as _;

    /// Where one page leaves a [`super::Binned`] for the next: this tab's own storage.
    #[cfg(feature = "settings")]
    const BINNED: &str = "starbase.binned";

    #[cfg(feature = "settings")]
    fn tab() -> Option<web_sys::Storage> {
        web_sys::window()?.session_storage().ok()?
    }

    #[cfg(feature = "settings")]
    pub fn leave(b: &super::Binned) {
        if let Some(s) = tab() {
            let _ = s.set_item(BINNED, &b.leave(js_sys::Date::now()));
        }
    }

    #[cfg(feature = "settings")]
    pub fn take() -> Option<super::Binned> {
        let s = tab()?;
        let text = s.get_item(BINNED).ok()??;
        let _ = s.remove_item(BINNED);
        super::Binned::found(&text, js_sys::Date::now())
    }

    /// The server's answer.
    pub async fn delete(url: &str) -> Result<String, String> {
        let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
        let w = web_sys::window().ok_or("no window")?;
        let init = web_sys::RequestInit::new();
        init.set_method("DELETE");
        init.set_credentials(web_sys::RequestCredentials::SameOrigin);
        let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(js)?;
        let resp: web_sys::Response = wasm_bindgen_futures::JsFuture::from(w.fetch_with_request(&req))
            .await
            .map_err(|_| "the file server can't be reached".to_string())?
            .dyn_into()
            .map_err(js)?;
        let status = resp.status();
        let text = match resp.text() {
            Ok(p) => wasm_bindgen_futures::JsFuture::from(p).await.ok().and_then(|t| t.as_string()).unwrap_or_default(),
            Err(_) => String::new(),
        };
        if status < 400 { Ok(text) } else { Err(super::bin_reason(status, &text)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_open_drive_account_windows() {
        assert_eq!(settings_link("../"), "../?ss_account=settings");
        assert_eq!(account_link("/drive/?dir=a", "profile"), "/drive/?dir=a&ss_account=profile");
    }

    #[test]
    fn only_known_account_windows_open_from_the_address() {
        assert_eq!(account_page(Some("settings")), Some("settings"));
        assert_eq!(account_page(Some("profile")), Some("profile"));
        assert_eq!(account_page(Some("people")), None);
        // Every section Drive draws can be linked to, and its link opens a window Drive allows.
        for (id, page) in [("appearance", "settings"), ("photos", "photos-settings"), ("folders", "folders"), ("backups", "backups")] {
            let link = settings_section_link("../", id);
            assert_eq!(link, format!("../?ss_account={page}"));
            assert_eq!(account_page(Some(page)), Some(page));
        }
        assert_eq!(account_page(None), None);
    }

    #[test]
    fn bin_failures_say_why() {
        assert_eq!(bin_reason(409, r#"{"error":"the file is locked"}"#), "the file is locked");
        assert_eq!(bin_reason(403, ""), "you can't move this file");
        assert_eq!(bin_reason(500, "oops"), "error 500");
    }

    #[cfg(feature = "settings")]
    const ANSWER: &str = r#"{"ok":true,"bin":"Plan (2).xlsx","original":"ada/Trips/Plan \"A\".xlsx","space":"ada"}"#;

    #[cfg(feature = "settings")]
    #[test]
    fn a_file_shared_by_itself_cannot_be_put_back() {
        let of = |original: &str| Binned { id: "f7".into(), bin: "Plan.xlsx".into(), original: original.into(), space: "ada".into() };
        assert!(!of("~f7/Plan.xlsx").undoable());
        assert_eq!(of("~f7/Plan.xlsx").note(), "\u{201c}Plan.xlsx\u{201d} moved to its owner's bin. Only they can put it back.");
        for shared in ["~d1/Trips/Plan.xlsx", "ada/Plan.xlsx"] {
            assert!(of(shared).undoable(), "{shared}");
            assert_eq!(of(shared).note(), "\u{201c}Plan.xlsx\u{201d} moved to bin");
        }
    }

    #[cfg(feature = "settings")]
    #[test]
    fn drive_hears_what_was_binned_once_and_soon() {
        let b = Binned::from_answer("../api/files/f7", ANSWER);
        let want = Binned { id: "f7".into(), bin: "Plan (2).xlsx".into(), original: "ada/Trips/Plan \"A\".xlsx".into(), space: "ada".into() };
        assert_eq!(b, want);
        assert_eq!(b.note(), "\u{201c}Plan \"A\".xlsx\u{201d} moved to bin");
        assert!(b.undoable());
        let left = b.leave(5_000.0);
        assert_eq!(Binned::found(&left, 5_000.0 + 59_000.0), Some(want));
        assert_eq!(Binned::found(&left, 5_000.0 + 61_000.0), None, "too long ago");
        assert_eq!(Binned::found(&left, 1_000.0), None, "the clock went back");
        assert_eq!(Binned::found("not ours", 5_000.0), None);
    }

    /// It is in the Bin whatever the answer reads like: the message comes without its Undo.
    #[cfg(feature = "settings")]
    #[test]
    fn an_answer_that_does_not_read_still_says_so() {
        let b = Binned::from_answer("api/files/f7", "<html>");
        assert_eq!((b.bin.as_str(), b.note().as_str()), ("", "Moved to bin"));
    }

    #[test]
    fn off_the_browser_the_file_stays() {
        let got = std::rc::Rc::new(std::cell::RefCell::new(None));
        let g = got.clone();
        move_to_bin_then_go("api/files/x", "../", move |r| *g.borrow_mut() = Some(r));
        assert!(matches!(&*got.borrow(), Some(Err(_))));
    }
}
