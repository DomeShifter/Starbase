// Starbase grammar checking: the background worker all apps share (served at /spell/grammar/).
// grammar.js and grammar_bg.wasm are the `grammar` binary of crates/grammar-worker (Harper),
// built by Trunk with the Sheets app and given these fixed names by the hook in app/Trunk.toml.
// The binary posts {"ready":true} itself once it runs; a failure to load is reported here.
try {
  importScripts("./grammar.js");
  wasm_bindgen({ module_or_path: "./grammar_bg.wasm" }).catch(function (e) {
    postMessage(JSON.stringify({ error: "grammar checker did not start: " + e }));
  });
} catch (e) {
  postMessage(JSON.stringify({ error: "grammar checker did not load: " + e }));
}
