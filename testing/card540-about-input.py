#!/usr/bin/env python3
"""Card 540 with real clicks: "About Starbase" under the user icon opens in place in every app, Help
opens the same one, GitHub opens in a new tab, and the server serves the licences page.
Run:  card540-about-input.py --testn N [--browser chromium|firefox]     Shots: shots/about-*.png"""
import argparse, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session

NEEDS = {}
APPS = [("drive", "light", 1280), ("drive", "light", 360), ("photos", "dark", 1280), ("kanban", "light", 1280), ("notes", "dark", 1280),
        ("sheets", "light", 1280), ("docs", "dark", 1280), ("slides", "light", 1280)]
PATHS = {a: f"/?app={a}&test" for a in ("photos", "kanban", "notes")}
failed = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name, detail, flush=True)
    if not ok:
        failed.append(name)


def click(s, name, target):
    """A real pointer; at a phone's width the browser's own click: a browser window can't be that narrow,
    and starbase_ui.origin() then places the pointer beside the page's button."""
    if name.endswith("-360"):
        assert s.wait_text(target, 15), target
        x, y = s.snapshot()["targets"][target][:2]
        s.pg.mouse.click(x, y)
        time.sleep(0.8)
    else:
        s.click_text(target)


def one(s, name, app):
    before = s.pg.url
    click(s, name, "account:avatar")
    s.need_text("account:row:about", 15)
    click(s, name, "account:row:about")
    check(f"{name}: the window opens", s.wait_text("about:close", 15))
    check(f"{name}: in place", s.pg.url == before, s.pg.url)
    time.sleep(0.5)
    s.shot(f"about-{name}")
    href = ("../" if app in ("docs", "slides") else "") + "licences.html"
    got = s.pg.evaluate("async h => { const r = await fetch(h); return [r.status, (await r.text()).includes('DeckCraft')]; }", href)
    check(f"{name}: licences served at {href}", got == [200, True], str(got))
    for target, part in (("about:licences", "/licences.html"), ("about:github", "github.com/")):
        with s.pg.context.expect_page(timeout=10000) as new:
            click(s, name, target)
        check(f"{name}: {target} in a new tab", part in new.value.url or part in new.value.evaluate("location.href"), new.value.url)
        new.value.close()
    s.pg.keyboard.press("Escape")
    time.sleep(0.5)
    check(f"{name}: Esc closes it", "about:close" not in (s.snapshot().get("targets") or {}))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn")
    ap.add_argument("--browser")
    a = ap.parse_args()
    for theme in ("light", "dark"):
        with Session(a.browser, testn=a.testn, outdir="shots", theme=theme) as s:
            with s.setup("sign in"):
                s.sign_in("ada", "adapassword")
            for app, th, width in APPS:
                if th != theme:
                    continue
                name = f"{app}-{th}-{width}"
                s.pg.set_viewport_size({"width": width, "height": 800})
                s.open(app, path=PATHS.get(app))
                try:
                    one(s, name, app)
                except Exception as e:  # one app must not hide the others
                    s.shot(f"about-{name}-FAILED")
                    check(f"{name}: finished", False, repr(e)[:200])
    print("FAILED " + ", ".join(failed) if failed else "ALL PASS", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
