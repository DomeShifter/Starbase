//! The browser side: the background worker that holds the grammar checker.
//!
//! Created on first use ([`Checker::start`]), so a visit that never checks grammar never
//! downloads the checker. Everything slow (the download, start-up, each check) happens in the
//! worker; the page only posts and reads short text messages.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::{Dialect, Feeder, Finding, State};

type Inbox = Rc<RefCell<Vec<Result<String, String>>>>;

/// The worker and the conversation with it.
#[derive(Default)]
pub struct Checker {
    worker: Option<web_sys::Worker>,
    inbox: Inbox,
    feeder: Feeder,
    // Kept alive for as long as the worker may call them.
    on_message: Option<Closure<dyn FnMut(web_sys::MessageEvent)>>,
    on_error: Option<Closure<dyn FnMut(web_sys::Event)>>,
}

impl Checker {
    pub fn state(&self) -> State {
        self.feeder.state()
    }

    pub fn feeder(&self) -> &Feeder {
        &self.feeder
    }

    /// Starts the worker (once). `wake` is called whenever it has said something, so the app can
    /// repaint and call [`Checker::poll`].
    pub fn start(&mut self, wake: impl Fn() + 'static) {
        if self.state() != State::Idle {
            return;
        }
        self.feeder.started();
        let worker = match web_sys::Worker::new(crate::WORKER_URL) {
            Ok(w) => w,
            Err(e) => {
                self.feeder.fail(&format!("worker not started: {e:?}"));
                return;
            }
        };
        let wake = Rc::new(wake);
        let (inbox, w) = (self.inbox.clone(), wake.clone());
        let on_message = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |e: web_sys::MessageEvent| {
            if let Some(text) = e.data().as_string() {
                inbox.borrow_mut().push(Ok(text));
                w();
            }
        });
        let inbox = self.inbox.clone();
        let on_error = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
            inbox.borrow_mut().push(Err("the grammar worker stopped (could not load, or crashed)".to_string()));
            wake();
        });
        worker.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        worker.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        self.on_message = Some(on_message);
        self.on_error = Some(on_error);
        self.worker = Some(worker);
    }

    /// What the worker has answered since the last call: (paragraph, findings) pairs.
    pub fn poll(&mut self) -> Vec<(String, Vec<Finding>)> {
        let messages = std::mem::take(&mut *self.inbox.borrow_mut());
        let mut out = Vec::new();
        for m in messages {
            match m {
                Ok(text) => out.extend(self.feeder.receive(&text)),
                Err(why) => out.extend(self.feeder.fail(&why)),
            }
        }
        out
    }

    /// Whether [`Checker::check`] would send now (ready, nothing in flight).
    pub fn wants_work(&self) -> bool {
        self.feeder.wants_work()
    }

    /// Hands paragraphs to the worker. Returns them back if it could not take them.
    pub fn check(&mut self, dialect: Dialect, texts: Vec<String>) -> Result<(), Vec<String>> {
        let Some(worker) = &self.worker else { return Err(texts) };
        if !self.feeder.wants_work() || texts.is_empty() {
            return Err(texts);
        }
        let Some(msg) = self.feeder.send(dialect, texts) else { return Ok(()) };
        if let Err(e) = worker.post_message(&JsValue::from_str(&msg)) {
            self.inbox.borrow_mut().push(Err(format!("message not sent: {e:?}")));
        }
        Ok(())
    }
}
