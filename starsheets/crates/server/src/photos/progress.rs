//! What the background workers still have to do for the signed-in person (card 194):
//! `GET api/photos/background` → `{"phase", "left", "done", "total", "paused", "eta_minutes", "eta"}`.
//!
//! * `phase`: `"faces"` (finding faces), `"recheck"` (checking again after a finder update), `"tags"`
//!   (adding AI tags), `"model"` (AI tags are on but the picture model is not there yet), or null
//!   when nothing runs.
//! * Every number is per person: only the pictures the face and tag workers walk for that person
//!   (their own Photos folders). No server-wide total is ever returned, so done + left = total.
//! * `eta`: the time left in words ("3 h"); `eta_minutes` the number behind it. Both null while no
//!   steady rate is known or while the work is paused.
//! * The answer is kept 60 s per person (the app asks every 30 s while something runs).
//!
//! The rate is pictures finished per minute of WORKING time (gaps longer than [`IDLE_GAP`] between two
//! finished pictures, such as time paused, off or waiting, do not count), over the last
//! [`WINDOW_SECS`] of working time.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};

use super::{faces, ml::Purpose, service, tags};
use crate::{App, Shared, auth, error, send_json};

/// A gap between two finished pictures longer than this was not working time.
const IDLE_GAP: f64 = 60.0;
/// The rate averages this many seconds of working time.
const WINDOW_SECS: f64 = 600.0;
/// No time estimate before this many pictures are done in this run, or this much working time.
const MIN_DONE: u64 = 50;
const MIN_WORK_SECS: f64 = 180.0;
/// A run ends after this long with nothing finished: the next picture starts a new one.
const RUN_ENDS: f64 = 1800.0;
/// No estimate over this many minutes (30 days).
const MAX_MINUTES: f64 = 30.0 * 24.0 * 60.0;
const KEEP_SAMPLES: usize = 8192;
/// How long one person's answer is reused.
const CACHE: Duration = Duration::from_secs(60);

/// When pictures were finished (seconds on any steady clock), for one kind of work.
#[derive(Default)]
pub struct Rate {
    at: VecDeque<f64>,
    /// Pictures finished in the current run.
    run: u64,
}

impl Rate {
    /// A picture was finished at `t`.
    pub fn record(&mut self, t: f64) {
        if self.at.back().is_some_and(|&last| t - last > RUN_ENDS) {
            self.at.clear();
            self.run = 0;
        }
        self.at.push_back(t);
        self.run += 1;
        if self.at.len() > KEEP_SAMPLES {
            self.at.pop_front();
        }
    }

    /// Pictures per minute of working time up to `now`, once it is steady; none when nothing was
    /// finished lately (paused, off, waiting) or the sample is still small.
    pub fn per_minute(&self, now: f64) -> Option<f64> {
        let last = *self.at.back()?;
        if now - last > IDLE_GAP || self.run < MIN_DONE {
            return None;
        }
        let (mut work, mut n) = (0.0, 0u64);
        let mut it = self.at.iter().rev();
        let mut newer = *it.next()?;
        for &t in it {
            let gap = newer - t;
            if gap <= IDLE_GAP {
                work += gap;
                n += 1;
            }
            if work >= WINDOW_SECS {
                break;
            }
            newer = t;
        }
        (work >= MIN_WORK_SECS && n > 0).then(|| n as f64 / (work / 60.0))
    }
}

/// The time left in minutes: `left` pictures at `per_minute`; none when over 30 days.
pub fn minutes_left(left: u64, per_minute: f64) -> Option<f64> {
    let m = left as f64 / per_minute;
    (m.is_finite() && m <= MAX_MINUTES).then_some(m)
}

/// The one rounding rule for every time shown: under 5 min "less than 5 min"; under 1 h the nearest
/// 5 min; 1 to 10 h the nearest half hour; over 10 h whole hours; over 2 days, days.
pub fn round_eta(minutes: f64) -> String {
    let hours = |h: f64| {
        let whole = h.floor() as u64;
        if h.fract() >= 0.5 { format!("{whole} h 30 min") } else { format!("{whole} h") }
    };
    if minutes < 5.0 {
        return "less than 5 min".into();
    }
    if minutes < 60.0 {
        let five = ((minutes / 5.0).round() * 5.0) as u64;
        return if five >= 60 { "1 h".into() } else { format!("{five} min") };
    }
    let h = minutes / 60.0;
    if h < 10.0 {
        return hours((h * 2.0).round() / 2.0);
    }
    if h < 48.0 {
        return format!("{} h", h.round() as u64);
    }
    let days = (h / 24.0).round() as u64;
    format!("{days} days")
}

/// Rates for both kinds of work, and the cached answers.
#[derive(Default)]
pub struct Background {
    faces: Mutex<Rate>,
    tags: Mutex<Rate>,
    cache: Mutex<HashMap<String, (Instant, Value)>>,
    start: Mutex<Option<Instant>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Faces,
    Tags,
}

impl Background {
    fn secs(&self) -> f64 {
        self.start.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Instant::now).elapsed().as_secs_f64()
    }
    /// A picture's faces (or its AI tags) were just finished.
    pub fn finished(&self, kind: Kind) {
        let t = self.secs();
        let m = if kind == Kind::Faces { &self.faces } else { &self.tags };
        m.lock().unwrap_or_else(|e| e.into_inner()).record(t);
    }
    pub fn per_minute(&self, kind: Kind) -> Option<f64> {
        let now = self.secs();
        let m = if kind == Kind::Faces { &self.faces } else { &self.tags };
        m.lock().unwrap_or_else(|e| e.into_inner()).per_minute(now)
    }
}

/// What the person's workers still have to do, from the counts. Pure: the tests feed it numbers.
pub struct Counts {
    pub faces_on: bool,
    pub faces_done: u64,
    pub faces_all: u64,
    /// Pictures looked at by an older finder version.
    pub faces_old: u64,
    pub tags_on: bool,
    pub tags_done: u64,
    pub model_missing: bool,
    pub paused: bool,
}

pub fn answer(c: &Counts, faces_rate: Option<f64>, tags_rate: Option<f64>) -> Value {
    let (phase, done, total, left, rate) = if c.faces_on && c.faces_done < c.faces_all {
        ("faces", c.faces_done, c.faces_all, c.faces_all - c.faces_done, faces_rate)
    } else if c.faces_on && c.faces_old > 0 {
        ("recheck", c.faces_done - c.faces_old, c.faces_done, c.faces_old, faces_rate)
    } else if c.tags_on && c.tags_done < c.faces_all {
        (if c.model_missing { "model" } else { "tags" }, c.tags_done, c.faces_all, c.faces_all - c.tags_done, tags_rate)
    } else {
        return json!({"phase": null, "left": 0, "done": c.faces_all, "total": c.faces_all, "paused": false, "eta_minutes": null, "eta": null});
    };
    let m = if c.paused || phase == "model" { None } else { rate.and_then(|r| minutes_left(left, r)) };
    json!({"phase": phase, "left": left, "done": done, "total": total, "paused": c.paused, "eta_minutes": m, "eta": m.map(round_eta)})
}

/// The person's own pictures: the thumbnails the workers walk for them (their folders, state ready).
pub(super) fn person_thumbs(a: &App, s: &super::Photos, me: &Option<auth::User>) -> HashSet<String> {
    let paths = s.with_db(faces::thumb_paths).unwrap_or_default();
    let Some(user) = me.as_ref().filter(|_| a.store.spaces) else {
        return paths.into_iter().map(|(t, _)| t).collect();
    };
    let scope = crate::mounts::photo_scope(&a.store, user);
    paths
        .into_iter()
        .filter(|(_, p)| crate::store::space_of(p) == user.username && super::Photos::library_allows(p, scope.as_deref()))
        .map(|(t, _)| t)
        .collect()
}

impl super::Photos {
    /// The person's progress now (cached [`CACHE`]).
    pub fn background(&self, a: &App, me: &Option<auth::User>) -> Value {
        let who = super::people::user(me).to_string();
        if let Some((at, v)) = self.ml.bg.cache.lock().unwrap_or_else(|e| e.into_inner()).get(&who)
            && at.elapsed() < CACHE
        {
            return v.clone();
        }
        let v = self.background_now(a, me);
        self.ml.bg.cache.lock().unwrap_or_else(|e| e.into_inner()).insert(who, (Instant::now(), v.clone()));
        v
    }

    fn background_now(&self, a: &App, me: &Option<auth::User>) -> Value {
        let thumbs = person_thumbs(a, self, me);
        let model = crate::mounts::face_model(&a.store, me.as_ref(), self.face_model());
        let faces_on = self.faces_on() && !model.ends_with(":unavailable") && self.missing_models(Purpose::Faces).is_empty();
        let (done, all, _, rechecked) = self.with_db(|ix| faces::progress_in(ix, &model, &thumbs)).unwrap_or((0, thumbs.len() as u64, 0, 0));
        let tags_on = self.tags_on();
        // The model name is read first: tags_model() takes the index lock itself, and taking it
        // again inside with_db would hang this thread with the store lock held (2026-12-04
        // outage); Photos::db now panics on that instead (card 331 B6).
        let tags_done = if tags_on {
            let model = self.tags_model();
            self.with_db(|ix| tags::done_in(ix, model, &thumbs))
        } else {
            0
        };
        let c = Counts {
            faces_on,
            faces_done: done.min(all),
            faces_all: thumbs.len() as u64,
            faces_old: done.saturating_sub(rechecked),
            tags_on,
            tags_done,
            model_missing: tags_on && !self.missing_models(Purpose::Tags).is_empty(),
            paused: self.queued() != (0, 0),
        };
        answer(&c, self.ml.bg.per_minute(Kind::Faces), self.ml.bg.per_minute(Kind::Tags))
    }
}

pub async fn route(app: &Shared, me: Option<auth::User>) -> Response<Body> {
    if app.auth && me.is_none() {
        return error(401, "Sign in first.");
    }
    // Card 312 S2b: counts read from the faces index (its own lock) and the person's folder
    // settings, nothing written: WITHOUT the store lock, so a cold count (after a restart) no
    // longer holds everyone's files up.
    let a = app.clone();
    match super::routes::off(move || match service(&a.store) {
        Some(s) => s.background(&a, &me),
        None => json!({"phase": null}),
    })
    .await
    {
        Some(v) => send_json(&v, 200),
        None => error(503, "Try again in a moment."),
    }
}

#[cfg(test)]
#[path = "progress_tests.rs"]
mod tests;
