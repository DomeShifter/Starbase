#!/usr/bin/env python3
"""Cards 631, 622 and 623, real clicks and keys in Docs. Chromium + Firefox, light + dark.
Shortcuts that are out do nothing, a letter typed after them is typed; an empty page follows the account's English (A4 or
Letter); rows for somebody who is viewing open no window; Word count shows the selected text's figures beside the
document's and Escape gives the page back; Format > Columns sets two columns, one Undo takes them back.
Run: card631-docs-menus-input.py --testn 24 [--browsers chromium,firefox] [--themes light,dark]"""
import os, subprocess, sys, threading, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]
THEMES = ["light", "dark"]
OUT = ["ctrl+F3", "ctrl+shift+F9", "alt+shift+i", "alt+shift+x", "F8", "ctrl+alt+n", "ctrl+alt+o", "ctrl+alt+s", "alt+F9", "alt+F8",
       "alt+F3", "shift+F1", "shift+F7", "ctrl+alt+g", "ctrl+shift+s", "ctrl+alt+v", "ctrl+F9"]
# The browser zooms on these.
ZOOM_KEYS = ["ctrl+minus", "ctrl+shift+minus", "ctrl+equal", "ctrl+shift+equal", "ctrl+0"]
# Firefox's own: its developer tools and its screenshot. They take the page away, so they are not pressed there.
FIREFOX_OWN = ["shift+F7", "ctrl+shift+s"]
TEXT = "The quick brown fox jumps over the lazy dog while seven small birds sing a calm morning song near the river. "


STEP = {"name": "start", "until": time.time() + 300}


def step(name, secs=60):
    """What is being done now, and how long it may take: `watch` ends this browser's run by name when it takes longer."""
    STEP.update(name=name, until=time.time() + secs)


def watch(tag):
    """A page that never answers blocks the script inside its question, so only another thread can end it."""
    while time.time() < STEP["until"]:
        time.sleep(1)
    print(f"FAIL [{tag}] no answer in time at step: {STEP['name']}", flush=True)
    os._exit(1)


def one(br, theme, base, testn):
    res = {}
    with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
        tag = f"{br}-{theme}"
        targets = lambda: s.snapshot("targets") or {}  # noqa: E731
        dialogs = lambda: s.snapshot("shell.dialogs") or {}  # noqa: E731
        def say(name, ok, detail=""):
            res[name] = bool(ok); print(f"  [{tag}] {'ok  ' if ok else 'FAIL'} {name} {detail}", flush=True); step(f"after {name}")
        def pick(*path):
            step("menu " + " > ".join(path))
            s.click_text("menu:" + path[0]); time.sleep(0.6)
            for p in path[1:]:
                s.click_text(p); time.sleep(0.8)
        def ratio():
            p = (s.snapshot("pages") or [None])[0]
            return round(p[3] / p[2], 2) if p else None
        def page_click():
            p = s.snapshot("pages")[0]
            s.click_xy(p[0] + p[2] / 2, p[1] + 120); time.sleep(0.4)
        for lang, want in (("en-US", 1.29), ("en-GB", 1.41)):
            step("open Docs", 240); s.open("docs", path="/docs/?test")
            s.pg.evaluate("l => localStorage.setItem('starsheets.spell', JSON.stringify({on: true, lang: l, grammar: true}))", lang)
            step("open Docs", 240); s.open("docs", path="/docs/?test"); time.sleep(2)
            say(f"paper-{lang}", ratio() == want, ratio())
        pick("File", "Page setup"); s.shot(f"{tag}-page-setup"); s.key("Escape")
        page_click()
        subprocess.run(["xdotool", "type", "--delay", "40", "alpha beta gamma"]); time.sleep(1)
        s.key("ctrl+a")
        look = lambda: (s.snapshot("text"), s.snapshot("selectedText"), s.snapshot("view"), dialogs().get("wordcraft"))  # noqa: E731
        first = look()
        need = "alpha beta gamma" in (first[0] or "").lower()  # the first letter may get its capital
        say("typed", need, repr(first[0]))
        changed = []
        for k in [k for k in OUT if br != "firefox" or k not in FIREFOX_OWN]:
            step(f"key {k}")
            s.key(k, settle=0.5)
            now = look()
            if now != first:
                changed.append(k)
                if now[3]: s.key("Escape")
                s.hook("text.insert", text="alpha beta gamma") if now[0] != first[0] else None
                s.key("ctrl+a"); first = look()
        say("keys-out", not changed, f"did something: {changed}")
        zoom, wrote = [s.pg.evaluate("devicePixelRatio")], []
        for k in ZOOM_KEYS + ["ctrl+shift+h"]:
            step(f"key {k}"); s.key("ctrl+a"); was = [s.snapshot(x) for x in ("text", "view", "format")]
            s.key(k, settle=1.0); zoom.append(s.pg.evaluate("devicePixelRatio"))
            if [s.snapshot(x) for x in ("text", "view", "format")] != was: wrote.append(k)
            s.key("ctrl+0", settle=1.0)
        say("zoom-keys-write-nothing", not wrote, f"wrote: {wrote}")
        print(f"  [{tag}] zoom after each of these keys (first: before): {zoom}", flush=True)
        s.key("ctrl+z")
        step("open Docs", 240); s.open("docs", path="/docs/?test"); time.sleep(1)
        page_click()
        for _ in range(4): s.hook("text.insert", text=TEXT)
        s.key("ctrl+Home")
        for _ in range(3): s.key("ctrl+shift+Right", settle=0.3)
        pick("Tools", "Word count"); time.sleep(0.6)
        s.shot(f"{tag}-word-count")
        figs = {k.split(": ")[1]: int(k.split(": ")[2]) for k in targets() if k.startswith("word count figure: ")}
        say("selected-beside-words", figs.get("Words") == 84 and figs.get("Selected words") == 3, figs)
        s.key("ctrl+b"); s.key("Escape"); time.sleep(0.4)
        still = [k for k in targets() if k.startswith("word count figure: ")]
        say("escape-closes", bool(figs) and not still and not dialogs().get("wordCount"))
        s.key("Right"); subprocess.run(["xdotool", "type", "--delay", "40", "zz"]); time.sleep(0.8)
        say("keyboard-back", "zz" in (s.snapshot("text") or ""), "")
        def line_end():
            s.key("ctrl+Home"); s.key("End"); c = s.snapshot("caret"); p = s.snapshot("pages")[0]
            return round((c["x"] - p[0]) / p[2], 2)
        wide = line_end()
        s.click_text("menu:Format"); time.sleep(0.5); s.click_text("Columns"); time.sleep(0.8); s.shot(f"{tag}-columns-menu")
        if "Two" in targets() or "item:Two" in targets() or s.wait_for(lambda: s._locate("Two", 2), 3):
            s.click_text("Two"); time.sleep(1)
        else: s.key("Escape"); s.key("Escape")
        narrow = line_end(); s.shot(f"{tag}-two-columns")
        say("two-columns", wide > 0.6 and narrow < 0.55, (wide, narrow))
        s.key("ctrl+z"); time.sleep(0.5)
        say("one-undo", line_end() == wide)
        s.hook("view.viewing", value=True); time.sleep(0.8)
        opened = []
        step("menu Insert"); s.click_text("menu:Insert"); time.sleep(0.8); s.shot(f"{tag}-viewer-insert"); s.key("Escape")
        for path in (("File", "Page setup"), ("Insert", "Link"), ("Insert", "Bookmark")):
            pick(*path)
            if dialogs().get("wordcraft"): opened.append(path[1])
            s.key("Escape"); s.key("Escape")
        say("viewer-rows-grey", not opened, f"opened: {opened}")
    return res


def one_run(br, theme, base, testn):
    """One browser and theme, in a process of its own (see `run`)."""
    threading.Thread(target=watch, args=(f"{br}-{theme}",), daemon=True).start()
    try: res = one(br, theme, base, testn)
    except Exception as e:  # noqa: BLE001
        res = {STEP["name"]: False}; print(f"  [{br}-{theme}] at step {STEP['name']}: {type(e).__name__}: {str(e)[:400]}", flush=True)
    ok = all(res.values())
    print(f"{'PASS' if ok else 'FAIL'} [{br}-{theme}] {res}", flush=True)
    return 0 if ok else 1


def run(argv):
    """Each browser and theme as its own process: one that is ended leaves the others their turn."""
    return sum(subprocess.run([sys.executable, "-u", os.path.abspath(__file__), *argv, "--one", br, theme]).returncode != 0
               for br in BROWSERS for theme in THEMES)


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d  # noqa: E731
    testn = int(arg("--testn", 0)) or None
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if arg("--themes"): THEMES[:] = arg("--themes").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/card631"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/card631docs", pyname="card631_docs_menus_input.py", shots_to=out))
    if "--one" in a:
        at = a.index("--one"); sys.exit(one_run(a[at + 1], a[at + 2], arg("--base"), testn))
    sys.exit(1 if run(a) else 0)
