#!/usr/bin/env python3
# Last updated: 2026-12-01T17:57:40Z
"""Real-input check of card 143 (one default font for new files: Roboto), Chromium + Firefox, dark.

Run:  ~/.claude/tools/starbase-browser-kit run card143 testing/card143_default_font_input.py
(the kit starts the test server on CT105, logs in as `claude`, ships this file + starbase_browser.py.)

What it checks, per browser:
 1. A new document (/docs/?new=1&test): the toolbar font is "Roboto"; no unsaved mark before typing. Then a real
    click into the page and typing "Hello": the text is there and the font is still "Roboto".
 2. A new presentation (/slides/?new=1&test): the font is "Roboto"; Roboto and Inter are both drawable; no unsaved mark.
 3. An existing deck whose theme font is Inter (made from the Plain deck template, theme switched to Inter, uploaded
    as is) opens in "Inter", not Roboto, with no unsaved mark: existing files keep their fonts.
Shots: card143-<browser>-docs.png, -slides.png, -old-deck.png. Exit code 1 on any FAIL."""
import io, json, re, sys, zipfile

from starbase_browser import session

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)


def hook_state(page, hook):
    page.wait_for_function(f"window.{hook} && window.{hook}.readyAt", timeout=60_000)
    raw = page.evaluate(f"async () => await {hook}.wait({hook}.state())")
    got = json.loads(raw)
    assert "ok" in got, got
    return got["ok"]


def find_font(st):
    """The current font, wherever this app's snapshot keeps it (format.font or shell.toolbar.font)."""
    for path in (("format", "font"), ("shell", "toolbar", "font"), ("toolbar", "font")):
        v = st
        for k in path:
            v = v.get(k) if isinstance(v, dict) else None
        if isinstance(v, str) and v:
            return v
    return None


def inter_deck(s):
    """An 'existing' deck saved before card 143: the Plain deck template with its theme font set to Inter."""
    r = s.ctx.request.post(s.base + "/api/templates/plain-deck")
    assert r.status == 201, f"template: {r.status}"
    src = s.ctx.request.get(s.base + f"/api/files/{r.json()['id']}").body()
    out = io.BytesIO()
    with zipfile.ZipFile(io.BytesIO(src)) as zin, zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as zout:
        for item in zin.infolist():
            data = zin.read(item.filename)
            if re.match(r"ppt/theme/theme\d+\.xml$", item.filename):
                data = re.sub(rb'(<a:latin typeface=")[^"]*(")', rb"\1Inter\2", data)
            zout.writestr(item, data)
    up = s.ctx.request.post(s.base + "/api/files?name=Old%20Inter%20deck.pptx&as_is=1", data=out.getvalue(),
                            headers={"content-type": "application/octet-stream"})
    assert up.status in (200, 201), f"upload: {up.status}"
    return up.json()["id"]


def run(browser):
    with session(browser=browser) as s:
        p = s.page
        # 1. New document
        p.goto(s.base + "/docs/?new=1&test", wait_until="commit")
        st = hook_state(p, "stardocs")
        check(find_font(st) == "Roboto", f"{browser}: new document font is Roboto (got {find_font(st)!r})")
        check(st.get("dirty") is False, f"{browser}: new document has no unsaved mark (dirty={st.get('dirty')!r})")
        p.mouse.click(650, 450)  # the page body (real input)
        p.keyboard.type("Hello")
        p.wait_for_timeout(500)
        st = hook_state(p, "stardocs")
        check("Hello" in (st.get("text") or ""), f"{browser}: typed text reached the document")
        check(find_font(st) == "Roboto", f"{browser}: typed text is Roboto (got {find_font(st)!r})")
        s.shot(f"card143-{browser}-docs")

        # 2. New presentation
        p.goto(s.base + "/slides/?new=1&test", wait_until="commit")
        st = hook_state(p, "starslides")
        check(find_font(st) == "Roboto", f"{browser}: new presentation font is Roboto (got {find_font(st)!r})")
        fonts = st.get("fonts") or []
        check("Roboto" in fonts and "Inter" in fonts, f"{browser}: Roboto and Inter both drawable ({fonts})")
        docs = st.get("documents") or []
        check(len(docs) >= 1 and not any(d.get("dirty") for d in docs), f"{browser}: new presentation not unsaved ({docs})")
        s.shot(f"card143-{browser}-slides")

        # 3. Existing Inter deck keeps Inter
        fid = inter_deck(s)
        p.goto(s.base + f"/slides/?file={fid}&test", wait_until="commit")
        hook_state(p, "starslides")
        p.wait_for_timeout(1500)  # the file arrives after the app is up
        st = hook_state(p, "starslides")
        check(find_font(st) == "Inter", f"{browser}: existing Inter deck still Inter (got {find_font(st)!r})")
        docs = st.get("documents") or []
        check(len(docs) >= 1 and not any(d.get("dirty") for d in docs), f"{browser}: existing deck not unsaved ({docs})")
        s.shot(f"card143-{browser}-old-deck")


if __name__ == "__main__":
    for b in sys.argv[1:] or ["chromium", "firefox"]:
        run(b)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)
