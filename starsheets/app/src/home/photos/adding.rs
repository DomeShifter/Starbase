//! Sending pictures to an album. One request names no more than an album holds, so a bigger choice goes in
//! several, one after the other, and their answers are told as one: nothing stays out without a word.

use serde_json::{Value as Json, json};
use starbase_design::album_adding::{MOST, left_words};
use starbase_design::browser_file::FOREIGN;

use super::albums::album_path;
use crate::store::{Backend, Method};

type Answer = Result<(u16, Vec<u8>), String>;

struct Sending {
    store: Backend,
    url: String,
    /// What a request says besides its pictures (a new album's name).
    body: Json,
    rest: Vec<String>,
    got: Vec<Json>,
    done: Box<dyn FnOnce(Answer)>,
}

/// Posts `ids` as the `files` of `body` to `url`: an album's `/add`, or `api/photos/albums` for a new one, which
/// the rest is then added to. `done` gets one answer, as if it had been one request.
pub(super) fn send(ctx: &egui::Context, store: &Backend, url: &str, body: Json, ids: Vec<String>, done: impl FnOnce(Answer) + 'static) {
    Sending { store: store.clone(), url: url.into(), body, rest: ids, got: Vec::new(), done: Box::new(done) }.next(ctx);
}

impl Sending {
    fn next(mut self, ctx: &egui::Context) {
        let piece: Vec<String> = self.rest.drain(..self.rest.len().min(MOST)).collect();
        let n = piece.len();
        let mut body = self.body.clone();
        body["files"] = json!(piece);
        let (store, url, ctx2) = (self.store.clone(), self.url.clone(), ctx.clone());
        store.call(ctx, Method::Post, &url, Some(body.to_string().into_bytes()), Box::new(move |a| self.took(&ctx2, n, a)));
    }

    /// The answer about the last `n` pictures sent.
    fn took(mut self, ctx: &egui::Context, n: usize, a: Answer) {
        let good = matches!(a, Ok((200, _)));
        if self.got.is_empty() && (!good || self.rest.is_empty()) {
            return (self.done)(a);
        }
        let mut stopped = None;
        match a {
            Ok((200, b)) => {
                let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                if let (true, Some(id)) = (self.url.ends_with("/albums"), v["id"].as_str()) {
                    self.url = format!("{}/{}/add", self.url, album_path(id));
                    self.body = json!({});
                }
                self.got.push(v);
            }
            a => {
                let n = n + self.rest.len();
                self.rest.clear();
                stopped = Some(match a {
                    Ok((s, b)) if !crate::home::undo::lost(s) => {
                        format!("The last {n} weren't added: {}", crate::home::photos::said(&serde_json::from_slice(&b).unwrap_or_default(), s))
                    }
                    Err(e) if e == FOREIGN => format!("The last {n} weren't added: {e}."),
                    _ => format!("There was no answer about the last {n}: some of them may be in the album."),
                });
            }
        }
        if self.rest.is_empty() {
            (self.done)(Ok((200, summed(&self.got, stopped).to_string().into_bytes())));
        } else {
            self.next(ctx);
        }
    }
}

/// The answers `got` as one. `stopped`: why there are no more of them.
fn summed(got: &[Json], stopped: Option<String>) -> Json {
    let sum = |f: &dyn Fn(&Json) -> Option<u64>| got.iter().filter_map(f).sum::<u64>();
    let left = left_words(|cause| sum(&|v| v["left_by"][cause].as_u64()));
    let left: Vec<String> = left.into_iter().chain(stopped).collect();
    let notes: Vec<&str> = got.iter().filter_map(|v| v["note"].as_str()).collect();
    let words = |w: String| if w.is_empty() { Json::Null } else { json!(w) };
    let (first, last) = (got.first().unwrap_or(&Json::Null), got.last().unwrap_or(&Json::Null));
    // A new album's own answer names no pictures: then there is nothing to take back one by one.
    let ids: Option<Vec<&Json>> = got.iter().map(|v| v["ids"].as_array()).collect::<Option<Vec<_>>>().map(|a| a.into_iter().flatten().collect());
    json!({"id": first["id"], "name": last["name"], "added": sum(&|v| v["added"].as_u64().or(v["count"].as_u64())),
        "there": sum(&|v| v["there"].as_u64()), "ids": ids, "left": words(left.join(" ")), "note": words(notes.join(" "))})
}
