#!/usr/bin/env python3
"""James, 25 Dec 2026: the Share window says what a public link gives away. Shares a document, a spreadsheet, a presentation
and a picture from Drive (there the window only knows "a file"), turns the Public link switch on and reads the warning.
Pictures dark and light, and one narrow. Exit 3 / INVALID when set-up fails (the test is broken, not the product)."""
import os, sys, time
from starbase_browser import unique_name
import starbase_ui

FAILS = []
def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok: FAILS.append(what)
def setup(ok, what, d=""):
    if not ok:
        print("INVALID: setup: " + what, str(d)[:300], flush=True); sys.exit(3)

WANT = {"docx": "whoever saved it last", "xlsx": "any hidden sheets, rows and columns", "pptx": "the speaker notes and any hidden slides", "jpg": "where a photo was taken"}
B = "firefox" if os.environ.get("SBK_BROWSER") == "firefox" else "chromium"
for theme in ("dark", "light"):
    with starbase_ui.Session(B, base=os.environ["SBK_BASE"], theme=theme, outdir=os.environ.get("SBK_SHOTS", "shots")) as u:
        u.sign_in("ada")
        files = {}  # new files for each look: a switch stays on
        for ext in WANT:
            if ext not in files:
                files[ext] = unique_name("pubwarn") + "." + ext
                r = u.ctx.request.post(u.base + f"/api/files?name={files[ext]}&as_is=1&folder=ada", data=b"test " + ext.encode())
                setup(r.status < 300, "upload " + ext, r.status)
        u.pg.set_viewport_size({"width": 1280, "height": 900})
        for ext, words in WANT.items():
            u.open("drive"); time.sleep(2)
            try:
                u.click_text(f"item:{files[ext]}", button=3); u.click_text("Share…"); time.sleep(2)
            except AssertionError as e:
                setup(False, f"open Share for {ext}", e)
            seen = lambda t: t in str(u.snapshot("share.public_warning") or "")
            check(u.snapshot("share.public.on") is False and not u.snapshot("share.public_warning"), f"{theme} {ext}: no warning while the switch is off")
            u.click_text("public:on"); time.sleep(1)
            setup(u.wait_for(lambda: u.snapshot("share.public.on") is True, 5), "the switch is on")
            u.shot(f"pubwarn-{theme}-{ext}")
            check(u.wait_for(lambda: seen(words), 5), f"{theme} {ext}: the warning fits the file")
        u.pg.set_viewport_size({"width": 360, "height": 720})
        u.open("drive"); time.sleep(2)
        u.click_text(f"item:{files['docx']}", button=3); u.click_text("Share…"); time.sleep(2)
        # Nothing was saved above, so the switch is off again. A small window folds the link part or has it below the edge.
        for step in (lambda: u.click_text("share: link settings"), lambda: u.scroll_to("public:on", secs=3)):
            try:
                step(); time.sleep(1)
            except AssertionError as e:
                print("INFO narrow:", e, flush=True)
        u.shot(f"pubwarn-{theme}-narrow-off")
        u.click_text("public:on"); time.sleep(1)
        u.shot(f"pubwarn-{theme}-narrow-clicked")
        setup(u.wait_for(lambda: u.snapshot("share.public.on") is True, 5), "the switch is on in a narrow window")
        try:
            u.scroll_to("public:view_only", secs=3)
        except AssertionError as e:
            print("INFO narrow:", e, flush=True)
        u.shot(f"pubwarn-{theme}-narrow")
        check(WANT["docx"] in str(u.snapshot("share.public_warning") or ""), f"{theme} narrow: the warning is there")
sys.exit(1 if FAILS else 0)
