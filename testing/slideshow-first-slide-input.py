#!/usr/bin/env python3
"""Slides with a real mouse and real keys: a slideshow begins on the slide it should, and the click, double click or held
Enter that starts it is not also "next slide". Started with the Slideshow button, View > Slideshow, View > Presenter
view and the menu search; after that one click in the show goes on by one slide.
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser].
Shots: shots/show-<browser>-*.png. Exit 1 on a FAIL, 3 = can't judge."""
import json, os, secrets, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {}
failed = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name, str(detail)[:200], flush=True)
    if not ok:
        failed.append(name)


def showing(s):
    """(slide, ended) of the running show, or None."""
    r = s.pg.evaluate("async () => JSON.stringify(await window.deckcraft.uiInspect())")
    r = json.loads(r)
    r = r.get("result", r) if isinstance(r, dict) else r
    assert "showing" in r, f"the page tells no show state: {str(r)[:200]}"
    v = r["showing"]
    return (v["slide"], v["ended"]) if v else None


def spot(s, name):
    s.wait_for(lambda: name in (s.snapshot("targets") or {}), 8)
    return s.snapshot("targets")[name][:2]


def click(gap):
    """One click, or two that are `gap` ms apart."""
    more = ["--repeat", "2", "--delay", str(gap)] if gap else []
    subprocess.run(["xdotool", "click", *more, "1"], check=True)


def start(s, way, gap):
    if way == "button":
        s._at(*spot(s, "Slideshow"))
    else:
        s.click_text("menu:View")
        time.sleep(0.5)
        s._at(*spot(s, f"item:{way}"))
    click(gap)


def click_show(s):
    """One click on the show itself: beside the presenter window, which may have opened under the mouse. The page must
    have heard it, or the run judges nothing."""
    for p in s.ctx.pages:
        if p != s.pg:
            x, y, w, h = p.evaluate("[screenX, screenY, outerWidth, outerHeight]")
            ox, oy = s.origin()
            size = s.pg.evaluate("[innerWidth, innerHeight]")
            free = [(px, py) for px in range(20, size[0], 40) for py in range(100, size[1], 40)
                    if not (x - 30 <= ox + px <= x + w + 30 and y - 60 <= oy + py <= y + h + 30)]
            print(f"  presenter window at {x},{y}, {w} x {h}; free spots of the show: {len(free)}", flush=True)
            s.need(free, "a spot of the show beside the presenter window")
            s._at(*free[len(free) // 2])
    s.pg.evaluate("""() => { window.clicks = 0; if (!window.counts) { window.counts = 1;
        addEventListener('pointerup', e => { if (e.isTrusted) window.clicks++; }, true); } }""")
    click(0)
    time.sleep(0.5)
    heard = s.pg.evaluate("window.clicks")
    s.need(heard == 1, "the show's page heard the click", heard)


def end(s):
    for _ in range(3):
        s.hook("show.end")
        if s.wait_for(lambda: showing(s) is None and not s.snapshot("fullscreen"), 5, 0.2):
            break
    s.need(showing(s) is None, "the show is over")
    time.sleep(0.8)


def held(s, name, keys, want):
    """Keys held down for 1.6 s: the page must really hear repeats."""
    s.pg.evaluate("""() => { window.again = 0; if (!window.hears) { window.hears = 1;
        addEventListener('keydown', e => { if (e.repeat && e.key === 'Enter') window.again++; }, true); } }""")
    for k in keys:
        subprocess.run(["xdotool", "keydown", k], check=True)
    time.sleep(1.6)
    for k in reversed(keys):
        subprocess.run(["xdotool", "keyup", k], check=True)
    time.sleep(0.6)
    again = s.pg.evaluate("window.again")
    print(f"  {name}: {again} repeats heard", flush=True)
    s.need(again > 3, "the held key repeats")
    now = showing(s)
    check(name, now == (want, False), now)


def main():
    br = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("SBK_BROWSER", "chromium")
    with Session(br, base=os.environ.get("SBK_BASE"), outdir="shots", theme="light") as s:
        with s.setup():
            s.sign_in("ada")
            stem = f"show-{secrets.token_hex(3)}"
            r = s.ctx.request.post(f"{s.base}/api/new?kind=slides&name={stem}&folder=&token={stem}")
            s.need(r.ok, "presentation made", r.status)
            s.open("slides", path=f"/slides/?file={r.json()['id']}&test")
            s.need(s.wait_for(lambda: s.snapshot("shell.serverName") and s.snapshot("slides"), 40), "opened")
            time.sleep(2)
            for i in (1, 2):
                s.hook("slide.new", at=i, layout="blank")
            for i in range(3):
                s.hook("slide.go", index=i)
                s.hook("insert.textBox", rect=[100, 300, 500, 80], text=f"THIS IS SLIDE {i + 1}")
            s.need(s.snapshot("slides") == 3, "three slides")
        for way, on, want in [("button", 0, 0), ("button", 1, 1), ("button", 2, 2), ("Slideshow", 1, 0), ("Presenter view", 1, 1)]:
            for gap in (0, 60, 120, 250):
                name = f"[{br}] {way}, slide {on + 1} picked, {f'double click {gap} ms' if gap else 'one click'}"
                s.hook("slide.go", index=on)
                time.sleep(0.4)
                start(s, way, gap)
                s.wait_for(lambda: showing(s), 6, 0.1)
                time.sleep(0.9)
                now = showing(s)
                if gap in (0, 120):
                    s.shot(f"show-{br}-{way.replace(' ', '')}-{on + 1}-{gap}")
                check(f"{name}: begins on slide {want + 1}", now == (want, False), now)
                click_show(s)
                then = showing(s)
                if now == (want, False):
                    check(f"{name}: then a click goes on by one", then == ((2, True) if want == 2 else (want + 1, False)), then)
                end(s)
        s.hook("slide.go", index=1)
        s.key("alt+slash")
        subprocess.run(["xdotool", "type", "--delay", "40", "slideshow"], check=True)
        time.sleep(0.8)
        held(s, f"[{br}] the menu search, Enter held down", ["Return"], 0)
        s.shot(f"show-{br}-search-held")
        s.key("Return")
        check(f"[{br}] Enter pressed again goes on by one", showing(s) == (1, False), showing(s))
        end(s)
    print("ALL PASS" if not failed else f"FAILED: {len(failed)}", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
