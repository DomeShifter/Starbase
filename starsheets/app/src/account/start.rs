//! Card 518: the page's first question to the server (`api/info`: who is signed in). Until it is answered there is only a
//! plain page. A server that is starting or busy is asked again, and from the second failure a quiet line says so. A file
//! of its own, declared in main.rs, so its tests run on the build box too (`account/mod.rs` is for the browser only).

use std::cell::RefCell;

use egui::Ui;
use serde_json::Value as Json;

const NOT_REACHED: &str = "The server can't be reached right now.";
/// Something answers, and will go on doing so until somebody does something about it.
const NOT_STARBASE: &str = "Something other than Starbase answers at this address. If this stays, check the address or your network.";

/// Why there is no answer, in words that are true for it: `status` 0 is no answer at all.
fn why(status: u16, body: &[u8]) -> String {
    let v: Json = serde_json::from_slice(body).unwrap_or_default();
    match (status, v["error"].as_str()) {
        (400.., Some(words)) => words.to_string(),
        (0 | 500..=599, _) => NOT_REACHED.to_string(),
        _ => NOT_STARBASE.to_string(),
    }
}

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
            self.why = why(status, &body);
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
