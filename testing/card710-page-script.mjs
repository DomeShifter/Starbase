// Card 710: the page script that takes accents and composed words to the cells, run in node against a stand-in for the page and
// for eframe's text agent. Quick, and knows nothing about real browsers: testing/card710-around-input.py does those.
// Run: node testing/card710-page-script.mjs [another index.html]
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
const html = readFileSync(process.argv[2] || new URL('../starsheets/app/index.html', import.meta.url), 'utf8');
// What comes after it in the page: the F3 listener, and in pages from before card 697 the Ctrl listener first.
const ends = ['// Sheets shortcuts that Firefox/Chrome also use', '// F3 steps through what the Find bar found'].map(s => html.indexOf(s)).filter(i => i >= 0);
const from = html.indexOf('window.__ssText = 0'), to = ends.length ? Math.min(...ends) : -1;
if (from < 0 || to < 0) { console.log('the script is not in index.html any more'); process.exit(3); }

class Page {
  constructor(goes, place = '1 0') {
    const p = this; this.on = {}; this.events = []; this.last = '';
    class HTMLInputElement {
      raw = ''; style = {}; attrs = {};
      get value() { return this.raw; } set value(v) { this.raw = v; }
      getAttribute(n) { return this.attrs[n] ?? null; } setAttribute(n, v) { this.attrs[n] = v; } hasAttribute(n) { return n in this.attrs; }
      dispatchEvent(e) { e.target = this; p.fire(e); return true; }
    }
    this.box = new HTMLInputElement(); this.box.previousElementSibling = { dispatchEvent() {} };
    class InputEvent { constructor(type, o) { Object.assign(this, { type, isTrusted: false }, o); } }
    this.w = { addEventListener: (n, f) => { (this.on[n] ??= []).push(f); } };
    vm.runInNewContext(html.slice(from, to), { window: this.w, document: { querySelector: () => this.box }, HTMLInputElement, InputEvent, KeyboardEvent: InputEvent, Object, ssWake: () => { this.woken = true; } });
    this.tell(goes, place);
  }
  tell(goes, place = this.w.__ssPlace) { Object.assign(this.w, { __ssText: goes, __ssPlace: place, __ssInk: ['black', 'white'] }); this.w.__ssTold?.(); }
  // The listeners of the page, then eframe's (text_agent.rs), unless the page stopped it.
  fire(e) {
    let stopped = false; e.stopImmediatePropagation = () => { stopped = true; }; e.target ??= this.box;
    for (const f of this.on[e.type] || []) { if (stopped) return; f(e); }
    if (stopped) return;
    const t = this.box.value, same = () => { let n = 0; while (n < t.length && t[n] === this.last[n]) n++; return n; };
    if (e.type === 'input') {
      if (same() < this.last.length) this.events.push(['delete', this.last.length - same()]);
      this.events.push([e.isComposing ? 'preedit' : 'text', t.slice(same())]); this.last = e.isComposing ? t.slice(0, same()) : t;
    } else if (e.type === 'compositionend') { this.events.push(['commit', t.slice(this.last.length)]); this.last = t; }
  }
  clear() { this.box.value = ''; this.last = ''; } // eframe's own
  key(key, code = key, composing = !!this.word, more = {}) { this.fire({ type: 'keydown', isTrusted: true, key, code, keyCode: composing ? 229 : 65, isComposing: composing, ...more }); }
  letter(t) { this.key(t, 'Key', false); this.box.raw += t; this.fire({ type: 'input', isTrusted: true, inputType: 'insertText', data: t }); }
  begin(t) { this.word = { at: this.box.raw }; this.fire({ type: 'compositionstart', isTrusted: true }); this.compose(t); }
  compose(t) { this.word.text = t; this.fire({ type: 'compositionupdate', isTrusted: true, data: t }); this.box.raw = this.word.at + t; this.fire({ type: 'input', isTrusted: true, isComposing: true, data: t }); }
  end(t = this.word.text) { this.box.raw = this.word.at + t; this.fire({ type: 'compositionend', isTrusted: false, data: t }); this.word = null; }
  down() { this.fire({ type: 'pointerdown', isTrusted: true }); }
  got() { return this.events.filter(([k, t]) => k !== 'preedit' && t !== '').map((e) => e.join(' ')).join(', '); }
}

let bad = 0;
function is(what, goes, want, f) {
  const p = new Page(goes); let got;
  try { f(p); got = p.got(); } catch (e) { got = String(e.stack); }
  if (got !== want) bad++;
  console.log(`${got === want ? 'PASS' : 'FAIL'} ${what} | ${got}${got === want ? '' : ` | wanted: ${want}`}`);
}
const the = (p) => { for (const c of 'the ') p.letter(c); p.events.length = 0; };
// Anywhere but the cells the script changes nothing.
is('another box: half a word, a click, then a letter', 0, 'commit wo, text x', (p) => { the(p); p.begin('w'); p.compose('wo'); p.down(); p.end(); p.letter('x'); });
is('another box: half a word, a click that empties the input first', 0, 'text x', (p) => { the(p); p.begin('wo'); p.down(); p.clear(); p.word.at = ''; p.end(''); p.letter('x'); });
is('another box: an accent', 0, 'commit ê', (p) => { p.key('Dead', 'BracketLeft', false); p.begin('^'); p.key('e', 'KeyE'); p.end('ê'); });
is('another box: a word while the cells get the keyboard', 0, 'commit wort', (p) => { p.begin('wo'); p.tell(1); p.end('wort'); });
is('another box: the input is emptied while the cells get the keyboard', 0, '', (p) => { p.begin('wo'); p.tell(1); p.clear(); p.word.at = ''; p.end(''); });
is('an open cell: half a word, a click in it', 2, 'commit wo, text x', (p) => { the(p); p.begin('wo'); p.down(); p.end(); p.letter('x'); });
is('an open cell: half a word, a click on another cell closes it', 2, 'text x', (p) => { the(p); p.begin('wo'); p.down(); p.tell(1); p.end(); p.letter('x'); });
is('an open cell: the same, and the input is emptied', 2, 'text x', (p) => { the(p); p.begin('wo'); p.down(); p.tell(1); p.clear(); p.word.at = ''; p.end(''); p.letter('x'); });
// The cells.
is('a cell: an accent', 1, 'text ê', (p) => { p.begin('^'); p.key('e', 'KeyE'); p.end('ê'); });
is('a cell: a capital with an accent', 1, 'text É', (p) => { p.begin('´'); p.key('Shift', 'ShiftLeft', false); p.key('E', 'KeyE', true); p.end('É'); });
is('a cell: ^ and Space', 1, 'text ^', (p) => { p.begin('^'); p.key(' ', 'Space'); p.end('^'); });
is('a cell: ^ given up with Escape', 1, '', (p) => { p.begin('^'); p.key('Escape', 'Escape'); p.end('^'); });
is('a cell: ^ and another window', 1, '', (p) => { p.begin('^'); p.key('Alt', 'AltLeft'); p.end('^'); });
is('a cell: ^ and another tab', 1, '', (p) => { p.begin('^'); p.key('Process', 'ControlLeft'); p.key('Process', 'Tab', true, { ctrlKey: true }); p.end('^'); });
is('a cell: half a word and another window', 1, 'text に', (p) => { p.begin('に'); p.end(); });
for (const a of '^´ˇ˘˙˛˝¯') is(`a cell: ${a} waits, a click`, 1, '', (p) => { p.begin(a); p.key('x', 'KeyX'); p.down(); p.end(); });
is('a cell: half a word, a click', 1, 'text に', (p) => { p.begin('に'); p.down(); p.end(); });
is('Enter closed the cell above while the accent waited', 2, 'text ê', (p) => { the(p); p.begin('^'); p.tell(1); p.clear(); p.key('e', 'KeyE'); p.end('ê'); });
is('the row is taken out while a word is composed', 1, 'text x', (p) => { p.begin('に'); p.tell(1, '1 1'); p.compose('にほ'); p.end('日本'); p.clear(); p.letter('x'); });
is('the row is taken out, and a click', 1, '', (p) => { p.begin('に'); p.tell(1, '1 1'); p.down(); p.end(); });
is('the row is taken out after Enter closed the cell above', 2, '', (p) => { p.begin('に'); p.tell(1); p.clear(); p.tell(1, '1 1'); p.end('日'); });
is('the next word after that goes in', 1, 'text ê', (p) => { p.begin('に'); p.tell(1, '1 1'); p.end('日'); p.begin('^'); p.key('e', 'KeyE'); p.end('ê'); });
is('a dialog comes while a word is composed', 1, '', (p) => { p.begin('に'); p.tell(0); p.end('日'); });
is('the open cell loses its row: eframe goes on with it', 2, 'commit 日本', (p) => { p.begin('に'); p.tell(2, '1 1'); p.end('日本'); });
{
  const p = new Page(1); p.begin('に'); const shown = p.box.style.opacity; p.tell(1, '1 1'); const after = p.box.attrs.style;
  const ok = shown === '1' && after === ''; if (!ok) bad++;
  console.log(`${ok ? 'PASS' : 'FAIL'} the preview shows, and goes with the row | ${shown} ${JSON.stringify(after)}`);
}
// What was composed for a cell that is gone or under a dialog: the app is woken to say it. An accent still waiting for its letter is no text.
function told(what, want, f) {
  const p = new Page(1); f(p);
  const got = JSON.stringify([p.w.__ssNotEntered ?? null, !!p.woken]), ok = got === JSON.stringify([want, !!want]); if (!ok) bad++;
  console.log(`${ok ? 'PASS' : 'FAIL'} ${what} | told: ${got}`);
}
told('the cell is dragged away under a word', ['1 0', '日本'], (p) => { p.begin('に'); p.tell(1, '1 1'); p.end('日本'); });
told('the same, and a click', ['1 0', 'に'], (p) => { p.begin('に'); p.tell(1, '1 1'); p.down(); p.end(); });
told('the same, and a dialog', ['1 0', 'に'], (p) => { p.begin('に'); p.tell(0, '1 1'); p.end(); });
told('a dialog comes while a word is composed', ['1 0', '日'], (p) => { p.begin('に'); p.tell(0); p.end('日'); });
told('the same, and a click in the dialog', ['1 0', 'に'], (p) => { p.begin('に'); p.tell(0); p.down(); p.end(); });
told('a dialog comes and goes while a word is composed', null, (p) => { p.begin('に'); p.tell(0); p.tell(1); p.end('日'); });
told('a dialog comes under ^', null, (p) => { p.begin('^'); p.tell(0); p.down(); p.end(); });
told('the cell is dragged away under ^', null, (p) => { p.begin('^'); p.tell(1, '1 1'); p.down(); p.end(); });
told('the cell is dragged away under a word that is given up', null, (p) => { p.begin('に'); p.tell(1, '1 1'); p.end(''); });
told('a word goes into its cell', null, (p) => { p.begin('に'); p.end('日'); });
told('the open cell loses its place', null, (p) => { p.tell(2); p.begin('に'); p.tell(2, '1 1'); p.end('日'); });
console.log(bad ? `${bad} FAILED` : 'ALL PASSED');
process.exit(bad ? 1 : 0);
