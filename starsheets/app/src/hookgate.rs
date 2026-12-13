//! Card 339: the test hook's per-frame snapshots are built only while a test or kit is attached.
//! The browser's `?test` hook calls [`attach`]; unit tests and kittests start attached (they read
//! the snapshots), and a test that wants the normal-user path calls [`detach`]. The flag is per
//! thread, which is one page in the browser and one test in the test runner.

use std::cell::Cell;

thread_local! {
    static ATTACHED: Cell<bool> = const { Cell::new(cfg!(test)) };
    static BUILT: Cell<u32> = const { Cell::new(0) };
}

/// True while a test or kit is attached, so snapshots are worth building.
#[allow(dead_code)]
pub fn on() -> bool {
    ATTACHED.with(Cell::get)
}

/// The browser test hook is installed (`?test`).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn attach() {
    ATTACHED.with(|a| a.set(true));
}

/// Back to the normal-user path (tests only).
#[cfg(test)]
pub fn detach() {
    ATTACHED.with(|a| a.set(false));
}

/// Counts one snapshot built (for the counter test).
pub fn built() {
    BUILT.with(|b| b.set(b.get().wrapping_add(1)));
}

/// How many snapshots this thread has built so far.
#[cfg(test)]
pub fn built_count() -> u32 {
    BUILT.with(Cell::get)
}
