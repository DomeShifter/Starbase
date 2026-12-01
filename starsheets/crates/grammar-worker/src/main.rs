//! The `grammar` binary. In the browser (wasm32) it is the background worker every Starbase app
//! shares: loaded by `/spell/grammar/worker.js`, it says "ready" and then answers each request
//! message. On a desktop it checks the lines of standard input and prints every finding with its rule and
//! kind, for trying rules out by hand: `echo "I could of gone." | cargo run -p starbase-grammar-worker`.

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::*;

    let scope: web_sys::DedicatedWorkerGlobalScope = js_sys::global().unchecked_into();
    let out = scope.clone();
    let on_message = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |e: web_sys::MessageEvent| {
        if let Some(request) = e.data().as_string() {
            let _ = out.post_message(&JsValue::from_str(&starbase_grammar_worker::answer(&request)));
        }
    });
    scope.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    // The worker lives as long as its page.
    on_message.forget();
    let _ = scope.post_message(&JsValue::from_str(&starbase_grammar::ready_json()));
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use std::io::BufRead;

    let dialect = starbase_grammar::Dialect::from_code(&std::env::args().nth(1).unwrap_or_default());
    let mut checker = starbase_grammar_worker::Checker::new(dialect);
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        // Every finding with its kind; "hidden" ones are advice the apps do not show.
        for (kind, f) in checker.check_all(&line) {
            let shown = if starbase_grammar::shown(&f.rule, &kind) { "shown" } else { "hidden" };
            println!(
                "{}..{} [{} / {kind}, {shown}] {:?} -> {:?}: {}",
                f.start,
                f.end,
                f.rule,
                line.get(f.start..f.end).unwrap_or(""),
                f.suggestions,
                f.message
            );
        }
    }
}
