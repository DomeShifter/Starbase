#!/usr/bin/env python3
"""Card 366 slice 2 (list E: the browser's clipboard.read()): Edit > Paste gives the same document as Ctrl+V.

Run:  SLOT=<slot> ~/.claude/tools/starbase-browser-kit run card366m testing/card366-menu-paste-input.py
Chromium runs everything; Firefox (which asks the person to confirm each clipboard.read()) runs the Ctrl+V and refusal parts. The test server is reached through the kit's
localhost forward, which is a secure context, so navigator.clipboard.read() exists.
1. The page puts a REAL rich copy on the clipboard (a heading, bold words, a 3-column table): a selected element + a real Ctrl+C.
2. Document 1: Edit menu > Paste (clipboard-read granted). Document 2: Ctrl+V. The test hook's `tables` (built by
   pasting::tables_state, as in the kittests) and `text` must be the SAME in both, with a positive control first: one table of
   2 rows x 3 columns, bold kept, the heading words present.
3. Refused read: the same menu paste in a third document with clipboard.read() rejecting (NotAllowedError) must show the
   "Press Ctrl+V now" card (hook field pastePromptShown), and that card's Ctrl+V then pastes the same document.
Exit 1 on any FAIL."""
import json, os, sys, time

from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}

FAILS = []
HTML = ("<h1>Quarterly heading</h1><p>Intro with <b>bold words</b> inside.</p>"
        "<table border=1><tr><td><b>Item</b></td><td>Qty</td><td>Price</td></tr>"
        "<tr><td>Tea</td><td>3</td><td>1.50</td></tr></table>")


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def state(p):
    p.wait_for_function("window.stardocs && window.stardocs.state", timeout=120_000)
    got = json.loads(p.evaluate("async () => await stardocs.wait(stardocs.state())"))
    assert "ok" in got, got
    return got["ok"]


def wait_for(fn, p, secs=8):
    end, last = secs * 1000, None
    while end > 0:
        last = fn(state(p))
        if last:
            return last
        p.wait_for_timeout(300)
        end -= 300
    return last


def put_on_clipboard(ctx, base):
    """A real copy: a selected rich element in its own tab, real Ctrl+C (HTML and plain text both land on the clipboard)."""
    q = ctx.new_page()
    q.goto(base + "/robots.txt", wait_until="commit")
    q.evaluate("""(h) => { document.body.innerHTML = '<div id=c366m contenteditable=true>' + h + '</div>';
      const d = document.getElementById('c366m'); d.focus(); const r = document.createRange(); r.selectNodeContents(d);
      const g = getSelection(); g.removeAllRanges(); g.addRange(r); }""", HTML)
    q.keyboard.press("Control+c")
    q.wait_for_timeout(400)
    q.close()


def fresh_doc(s, p):
    now = int(time.time() * 1000)
    r = p.request.post(s.base + f"/api/new?kind=doc&name=c366m-{now}&folder=&token=c366m{now}")
    assert r.status == 201, f"api/new answered {r.status}: {r.text()[:200]}"
    p.goto(s.base + "/docs/?file=" + r.json()["id"] + "&test", wait_until="commit")
    state(p)
    p.mouse.click(650, 450)
    p.wait_for_timeout(400)


def click_target(p, name):
    t = None
    for _ in range(20):
        t = (state(p).get("targets") or {}).get(name)
        if t:
            break
        p.wait_for_timeout(300)
    assert t, f"no target {name!r}: {sorted((state(p).get('targets') or {}))[:25]}"
    x, y = (t[0] + t[2] / 2, t[1] + t[3] / 2) if len(t) == 4 else (t[0], t[1])
    p.mouse.click(x, y)
    p.wait_for_timeout(700)


def menu_paste(p):
    click_target(p, "menu:Edit")
    click_target(p, "Paste")


def shape(p):
    st = wait_for(lambda s: s.get("tables") and s, p)
    return (st or {}).get("tables"), ((st or {}).get("text") or "")


def run():
    with session() as s:
        p = s.page
        ff = os.environ.get("SBK_BROWSER") == "firefox"  # Firefox asks the person to confirm each clipboard.read(): only the Ctrl+V and refusal parts run
        if not ff:
            s.ctx.grant_permissions(["clipboard-read", "clipboard-write"], origin=s.base)
        put_on_clipboard(s.ctx, s.base)

        if not ff:
            fresh_doc(s, p)
            check(state(p).get("tables") == [], "document 1 starts with no table", state(p).get("tables"))
            menu_paste(p)
            t1, text1 = shape(p)
            s.shot("card366m-menu")

        fresh_doc(s, p)
        p.keyboard.press("Control+v")
        t2, text2 = shape(p)
        s.shot("card366m-ctrlv")

        check(bool(t2) and len(t2) == 1 and (t2[0]["rows"], t2[0]["cols"]) == (2, 3), "positive control: Ctrl+V gives one 2x3 table", t2)
        if not ff:
            check(bool(t1) and len(t1) == 1 and (t1[0]["rows"], t1[0]["cols"]) == (2, 3), "Edit > Paste gives one 2x3 table", t1)
            check(bool(t1) and t1[0].get("bold") is True, "Edit > Paste keeps bold", t1)
            check("Quarterly heading" in text1 and "bold words" in text1, "Edit > Paste keeps the heading and bold words", text1)
            check(t1 == t2 and text1 == text2, "Edit > Paste and Ctrl+V give the same document", (t1, text1, t2, text2))

        # Refused read: clipboard.read() rejects; the note shows, then Ctrl+V on the card pastes the same document.
        fresh_doc(s, p)
        p.evaluate("() => { navigator.clipboard.read = () => Promise.reject(new DOMException('refused', 'NotAllowedError')); }")
        menu_paste(p)
        shown = wait_for(lambda st: st.get("pastePromptShown"), p, secs=6)
        check(shown is True, "a refused read shows the Press Ctrl+V card")
        check(state(p).get("tables") == [], "nothing was pasted by the refused read")
        s.shot("card366m-refused")
        p.keyboard.press("Control+v")
        t3, text3 = shape(p)
        check(t3 == t2 and text3 == text2, "the card's Ctrl+V pastes the same document", (t3, text3))
        check(wait_for(lambda st: st.get("pastePromptShown") is False, p) is True, "the card closes after the paste")


if __name__ == "__main__":
    run()
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)
