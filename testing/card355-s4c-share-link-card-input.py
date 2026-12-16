#!/usr/bin/env python3
"""Card 355 S4c (list E: real clipboard + real browser sizes): the Share window's Link access card.
Opens Share on a sheet file, turns the Public link switch on, presses Copy public link (the clipboard must hold the public
address), and screenshots 1280x800 and 360x720 to compare with the design mockups (design-v2-a-1280/-360).
Run: SBK_BROWSER=chromium SLOT=s355g ~/.claude/tools/starbase-browser-kit run JOB testing/card355-s4c-share-link-card-input.py
Exit 3 / INVALID when set-up fails (the test is broken, not the product)."""
import json, os, sys, time
from starbase_browser import unique_name
import starbase_ui

FAILS = []
def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok: FAILS.append(what)
    return ok
def setup(ok, what, d=""):
    if not ok:
        print("INVALID: setup: " + what, d, flush=True); sys.exit(3)

name = unique_name("s355g") + ".csv"
with starbase_ui.Session("chromium" if os.environ.get("SBK_BROWSER", "chromium") != "firefox" else "firefox", base=os.environ["SBK_BASE"], theme="light", outdir=os.environ.get("SBK_SHOTS", "shots")) as u:
    u.sign_in("ada")
    r = u.ctx.request.post(u.base + f"/api/files?name={name}&as_is=1&folder=ada", data=b"a,b\n1,2\n")
    setup(r.status < 300, "upload", r.status)
    try:
        u.ctx.grant_permissions(["clipboard-read", "clipboard-write"], origin=u.base)
    except Exception as e:
        print("INFO clipboard permission:", e, flush=True)
    for (w, h) in ((1280, 800), (360, 720)):
        u.pg.set_viewport_size({"width": w, "height": h})
        u.open("drive"); time.sleep(2)
        try:
            u.click_text(f"item:{name}", button=3); u.click_text("Share…"); time.sleep(2)
        except AssertionError as e:
            setup(False, f"open Share at {w}x{h}", e)
        setup(u.wait_for(lambda: "share:dialog" in json.dumps(u.snapshot()), 15), "Share window shows the link card")
        check("Copy public link" not in json.dumps(u.snapshot()), f"{w}: no Copy public link while the switch is off")
        u.shot(f"s4c-{w}-off")
        if w < 560:
            # Narrow: the link card is one "Link settings" row; open it first, or the switch is not on screen.
            u.click_text("share: link settings"); time.sleep(1)
        u.click_text("public:on"); time.sleep(1)
        # The click must really have turned the switch on (a click on nothing must not pass), and the top
        # line must say what Save will do, not that the link is already on.
        check(u.wait_for(lambda: u.snapshot("share.public.on") is True, 5), f"{w}: the switch is on before Save", u.snapshot("share.public"))
        st = str(u.snapshot("share.status") or "")
        check(st.startswith("After you press Save") and "Public link on" not in st, f"{w}: top line says what Save will do", st)
        u.shot(f"s4c-{w}-on-unsaved")
        if w < 560:
            # One shot scrolled to the bottom of the link card: the Format note and the stacked groups.
            try:
                u.scroll_to("public:view_only", secs=3)
            except AssertionError:
                pass
            u.shot(f"s4c-{w}-link-card-bottom")
    # Save creates the link; then reopen, press Copy public link and read the clipboard.
    u.pg.set_viewport_size({"width": 1280, "height": 800})
    u.open("drive"); time.sleep(2)
    u.click_text(f"item:{name}", button=3); u.click_text("Share…"); time.sleep(2)
    u.click_text("public:on"); u.click_text("share: save"); time.sleep(3)
    u.open("drive"); time.sleep(2)
    u.click_text(f"item:{name}", button=3); u.click_text("Share…"); time.sleep(2)
    setup(u.wait_for(lambda: "Copy public link" in json.dumps(u.snapshot()), 15), "Copy public link shows once the link is on")
    u.shot("s4c-1280-on")
    u.click_text("Copy public link"); time.sleep(1)
    clip = u.pg.evaluate("navigator.clipboard.readText()")
    check("/api/public/" in (clip or ""), "Copy public link put the public address on the clipboard", clip)
    u.pg.set_viewport_size({"width": 360, "height": 720}); time.sleep(2)
    u.shot("s4c-360-on")
sys.exit(1 if FAILS else 0)
