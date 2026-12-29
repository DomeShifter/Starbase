//! Card 518: the page's first question to the server (`api/info`: who is signed in). Until it is answered there is only a
//! plain page. A server that is starting or busy is asked again, and from the second failure a quiet line says so. A file
//! of its own, declared in main.rs, so its tests run on the build box too (`account/mod.rs` is for the browser only).

use std::cell::RefCell;

use egui::Ui;
use serde_json::Value as Json;

const NOT_REACHED: &str = "The server can't be reached right now.";

/// The answer, when it is the server's own. Anything else counts as none: an error, a proxy's words, the sign-in page of
/// a network.
pub(crate) fn info(status: u16, body: &[u8]) -> Option<Json> {
    serde_json::from_slice(body).ok().filter(|v| status == 200 && starbase_design::browser_file::tells_who(v))
}

/// How often the question failed, and why the last time.
#[derive(Default)]
pub(crate) struct Start {
    failures: u32,
    why: String,
}

impl Start {
    fn hear(&mut self, answer: Result<(u16, Vec<u8>), String>) -> Option<Json> {
        let (status, body) = answer.unwrap_or_default();
        let told = info(status, &body);
        if told.is_none() {
            self.failures += 1;
            let words = serde_json::from_slice::<Json>(&body).ok().filter(|v| status >= 400 && v["error"].is_string());
            self.why = words.map_or_else(|| NOT_REACHED.to_string(), |v| crate::home::said(&v, status));
        }
        told
    }

    /// The line on the plain page. One failure is not worth a word: the next try is a second away.
    fn line(&self) -> Option<String> {
        let stop = if self.why.ends_with(['.', '!', '?']) { "" } else { "." };
        (self.failures >= 2).then(|| format!("{}{stop} Trying again.", self.why))
    }

    pub(crate) fn ui(&self, ui: &mut Ui) {
        if let Some(line) = self.line() {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.4);
                crate::house::note(ui, &line);
            });
        }
    }
}

/// Asks with `ask` until the server answers, with `pause` in between; `failed` is called after each failure (the page is
/// drawn again). Once it is answered the line is gone.
pub(crate) async fn until_answered<F, P>(start: &RefCell<Start>, ask: impl Fn() -> F, pause: impl Fn(f64) -> P, failed: impl Fn()) -> Json
where
    F: Future<Output = Result<(u16, Vec<u8>), String>>,
    P: Future<Output = ()>,
{
    let told = starbase_design::reconnect::until_answered_with(
        || async {
            let answer = ask().await;
            let told = start.borrow_mut().hear(answer);
            if told.is_none() {
                failed();
            }
            told
        },
        pause,
    )
    .await;
    *start.borrow_mut() = Start::default();
    told
}

#[cfg(test)]
#[path = "start_tests.rs"]
mod tests;
