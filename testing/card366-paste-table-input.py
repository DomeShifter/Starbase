#!/usr/bin/env python3
"""Card 366 slice 1a (list E: the browser's clipboard): Ctrl+V in Docs keeps tables, bold and links.

Run:  SLOT=<slot> ~/.claude/tools/starbase-browser-kit run card366 testing/card366-paste-table-input.py [chromium firefox]
Per browser, a new document (/docs/?new=1&test), and for each of three real copies (an Excel-style range, a Google
Sheets range with a merged title and a link, a web table with a header and hostile links):
  the page puts the copy on the REAL clipboard (a selected element + a real Ctrl+C), a real Ctrl+V pastes it, and the
  test hook's `tables` (built by pasting::tables_state, the same function the kittests use) must show a table with
  N rows x M columns, bold, and only the https links.
Then, for the Sheets copy: Ctrl+Z removes the paste in ONE step; the same copy pasted with Ctrl+Shift+V gives plain
text (no table, the words are there). That the paste works at all also proves the wasm-only listener order
(install_html_paste before install_prompt_paste). A positive control (the Ctrl+V table seen through the same hook
read) comes before every "no table" check. Exit 1 on any FAIL, 3 when the page cannot be read."""
import json, sys

from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}

FAILS = []
MOD = "Control"

# (name, html, rows, cols, bold, links)
FIXTURES = [
    ("excel",
     "<table border=0 cellpadding=0 cellspacing=0 style='border-collapse:collapse'><tr><td style='font-weight:700'>Item</td>"
     "<td>Qty</td><td>Price</td></tr><tr><td>Tea</td><td align=right>3</td><td align=right>1.50</td></tr></table>",
     2, 3, True, []),
    ("sheets",
     "<table cellspacing=0 cellpadding=0 dir=ltr border=1 style='table-layout:fixed;border-collapse:collapse'><colgroup>"
     "<col width=100><col width=100></colgroup><tbody><tr><td style='font-weight:bold' colspan=2>Report</td></tr>"
     "<tr><td>A</td><td><a href='https://example.com/x'>link</a></td></tr></tbody></table>",
     2, 2, True, ["https://example.com/x"]),
    ("web",
     "<table><thead><tr><th>Head</th></tr></thead><tbody><tr><td><a href='https://example.com/w'>fine</a> "
     "<a href='javascript:alert(1)'>bad</a></td></tr></tbody></table>",
     2, 1, True, ["https://example.com/w"]),
]


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def state(p):
    p.wait_for_function("window.stardocs && window.stardocs.readyAt", timeout=120_000)
    got = json.loads(p.evaluate("async () => await stardocs.wait(stardocs.state())"))
    assert "ok" in got, got
    return got["ok"]


def wait_for(fn, p, secs=8):
    end = secs * 1000
    last = None
    while end > 0:
        last = fn(state(p))
        if last:
            return last
        p.wait_for_timeout(300)
        end -= 300
    return last


def copy_html(p, html):
    """Puts `html` on the real clipboard: a formatted element, selected, real Ctrl+C."""
    p.evaluate("""(h) => { const d = document.createElement('div'); d.id = 'c366src'; d.contentEditable = 'true';
      d.style.cssText = 'position:fixed;left:0;top:0;width:10px;height:10px;opacity:0.01;z-index:99999'; d.innerHTML = h;
      document.body.appendChild(d); d.focus(); const r = document.createRange(); r.selectNodeContents(d);
      const g = getSelection(); g.removeAllRanges(); g.addRange(r); }""", html)
    p.keyboard.press(f"{MOD}+c")
    p.wait_for_timeout(300)
    p.evaluate("() => document.getElementById('c366src').remove()")


def fresh_doc(s, p):
    p.goto(s.base + "/docs/?new=1&test", wait_until="commit")
    state(p)
    p.mouse.click(650, 450)  # the page body (real input)
    p.wait_for_timeout(400)


def run(br):
    with session(browser=br) as s:
        p = s.page
        for name, html, rows, cols, bold, links in FIXTURES:
            fresh_doc(s, p)
            check(state(p).get("tables") == [], f"{br} {name}: the new document starts with no table", state(p).get("tables"))
            copy_html(p, html)
            p.mouse.click(650, 450)
            p.wait_for_timeout(300)
            p.keyboard.press(f"{MOD}+v")
            got = wait_for(lambda st: st.get("tables"), p)
            t = (got or [{}])[0]
            check(bool(got) and len(got) == 1 and (t.get("rows"), t.get("cols")) == (rows, cols),
                  f"{br} {name}: Ctrl+V gives one table of {rows} rows x {cols} columns", got)
            check(t.get("bold") is bold, f"{br} {name}: bold kept", t)
            check(t.get("links") == links, f"{br} {name}: links are the https ones only", t)
            s.shot(f"card366-{br}-{name}")
            if name != "sheets":
                continue
            # One Ctrl+Z removes the whole paste (positive control above: the table was read the same way).
            p.keyboard.press(f"{MOD}+z")
            check(wait_for(lambda st: st.get("tables") == [], p) is True, f"{br}: one Ctrl+Z removes the pasted table")
            # Ctrl+Shift+V: the same copy, plain text only.
            copy_html(p, html)
            p.mouse.click(650, 450)
            p.wait_for_timeout(300)
            p.keyboard.press(f"{MOD}+Shift+v")
            plain = wait_for(lambda st: "link" in (st.get("text") or "") and st, p)
            check(bool(plain) and plain.get("tables") == [], f"{br}: Ctrl+Shift+V pastes plain text, no table",
                  (plain or {}).get("tables"))
            check("Report" in ((plain or {}).get("text") or ""), f"{br}: the plain words are in the document")
            s.shot(f"card366-{br}-plain")


if __name__ == "__main__":
    for b in sys.argv[1:] or ["chromium", "firefox"]:
        run(b)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)
