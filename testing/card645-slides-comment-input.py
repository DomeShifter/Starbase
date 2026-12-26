#!/usr/bin/env python3
"""Card 645, real input: in Slides a comment being typed is never lost. Judged by the comments in the deck, the
slideshow, full screen and the text on the slides, so that it also runs against a build without the window.
Args: BASE_URL --browser chromium|firefox [--shots DIR]. Needs starbase_ui.py (~/.claude/tools)."""
import json, os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/c645-in", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails, ran, ours = [], 0, False


def check(name, ok, detail=""):
    global ran
    ran += 1
    print(("PASS " if ok else "FAIL ") + f"[{br}] {name}" + ("" if ok else f" ({str(detail)[:300]})"), flush=True)
    if not ok:
        fails.append(name)


def fresh(s):
    s.pg.set_viewport_size({"width": 1200, "height": 600})
    s.open("slides"); time.sleep(3)  # a new file each time (the old ?new=1 address leads to Drive now)
    s.hook("slide.new"); time.sleep(1)


asked, leave = [], {"ok": True}


def on_dialog(d):
    asked.append(d.type)
    d.accept() if leave["ok"] else d.dismiss()


def tgts(s): return (s.snapshot() or {}).get("targets") or {}
def win(s): return ((s.snapshot() or {}).get("shell") or {}).get("comment") or {}
def show(s): return bool(s.snapshot("showing") or s.snapshot("fullscreen"))
def dump(s): return s.snapshot("shapeDump") or ""


def comments(s):
    r = s.hook("comment.list")
    found = []

    def walk(v):
        if isinstance(v, dict):
            if "text" in v and ("author" in v or "index" in v):
                found.append(v["text"])
            for x in v.values(): walk(x)
        elif isinstance(v, list):
            for x in v: walk(x)
    walk(r)
    return found


def end_show(s):
    if show(s):
        s.key("Escape")
        time.sleep(1)


def toolbar(s):
    # No target of its own in older builds: the button is found by its name in the page's accessibility data, or by the hook.
    if "tool:Add comment" in tgts(s):
        s.click_text("tool:Add comment")
    else:
        s.hook("app.dialog", id="comment")
    time.sleep(1)


def type_(s, t): s.pg.keyboard.type(t, delay=25); time.sleep(0.5)


with U.Session(br, base=base, outdir="shots", theme="light") as s:
    s.sign_in("ada")
    s.pg.on("dialog", on_dialog)
    fresh(s)
    toolbar(s)
    type_(s, "first line"); s.key("Enter"); type_(s, "second line")
    check("1 Enter is a new line, nothing is sent", comments(s) == [], comments(s))
    s.pg.keyboard.press("Control+Enter"); time.sleep(1.5)
    check("1 Ctrl+Enter sends one comment of two lines", comments(s) == ["first line\nsecond line"], comments(s))
    check("1 no show, no full screen", not show(s))
    s.shot(f"{br}-1-sent"); end_show(s)

    fresh(s)
    toolbar(s); type_(s, "half a thought"); s.key("Escape"); s.shot(f"{br}-2-kept")
    toolbar(s); s.shot(f"{br}-2-back"); s.pg.keyboard.press("Control+Enter"); time.sleep(1.5)
    check("2 after Esc the text is back", comments(s) == ["half a thought"], comments(s))
    end_show(s)

    fresh(s)
    toolbar(s); type_(s, "still here")
    at = tgts(s).get("Slideshow")
    check("3 the Slideshow button's place is known", bool(at), list(tgts(s)))
    if at:
        s.pg.mouse.move(*at); s.pg.mouse.down(); time.sleep(0.05); s.pg.mouse.up(); time.sleep(1.5)
        check("3 a click on Slideshow starts no show", not show(s))
        end_show(s)
    type_(s, "!"); s.pg.keyboard.press("Control+Enter"); time.sleep(1.5)
    check("3 window, text and keyboard are still there", comments(s) == ["still here!"], comments(s))
    end_show(s)

    if win(s) or "comment" in ((s.snapshot() or {}).get("shell") or {}):
        fresh(s)
        toolbar(s); type_(s, "not sent")
        s.shot(f"{br}-4-open-light")
        s.click_text("comment:cross"); time.sleep(0.5)
        check("4 the cross closes the window", win(s).get("open") is False and win(s).get("kept") == 1, win(s))
        # The deck itself is saved by now: only the comment can be the reason to ask.
        time.sleep(6)
        asked.clear(); leave["ok"] = False
        try:
            s.pg.reload(timeout=4000)
        except Exception as e:  # the reload that was refused
            print("reload:", type(e).__name__, flush=True)
        time.sleep(1); leave["ok"] = True
        check("4 the browser asks before the page is left", asked == ["beforeunload"], asked)
        toolbar(s)
        check("4 stayed: the text is back", win(s).get("text") == "not sent", win(s))
        s.click_text("comment:cancel"); time.sleep(0.5)

        fresh(s)
        s.pg.keyboard.press("Control+Alt+m"); s.pg.keyboard.type("typed at once")
        time.sleep(1)
        check("5 all letters typed right after Ctrl+Alt+M are in the box", win(s).get("text") == "typed at once", win(s))
        s.click_text("comment:cancel"); time.sleep(0.5)

        r = s.hook("insert.textBox", text="Tea")
        box = r.get("id") or (r.get("result") or {}).get("id") or (r.get("value") or {}).get("id")
        check("7 control: a text box was made", box is not None, r)
        s.hook("text.edit", id=box); time.sleep(0.5)
        type_(s, "Title")
        check("7 control: words go to the slide", dump(s).count("Title") == 1, dump(s)[:300])
        toolbar(s); type_(s, "note"); s.pg.keyboard.press("Control+Enter"); time.sleep(1)
        before = dump(s).count("Zebra")
        type_(s, "Zebra")
        check("7 after sending, typing goes to the slide, once", dump(s).count("Zebra") == 1 and before == 0 and comments(s) == ["note"], (dump(s)[:200], comments(s)))
        s.key("Escape"); s.key("Escape")

        s.pg.keyboard.press("Control+Enter"); time.sleep(1.5)
        check("6 with the window closed Ctrl+Enter starts the show", bool(s.snapshot("showing")))
        end_show(s)
        ours = True
if ours:
    with U.Session(br, base=base, outdir="shots", theme="dark") as s:
        s.sign_in("ada")
        s.pg.on("dialog", on_dialog)
        fresh(s)
        s.hook("insert.textBox", text="Tea in the garden shed")
        toolbar(s); type_(s, "in the dark")
        check("dark: the line names the text box", win(s).get("object") == 'the text box "Tea in the garden shed"', win(s))
        s.shot(f"{br}-open-dark")
        s.key("Escape"); toolbar(s); s.shot(f"{br}-back-dark")
print(f"{ran} checks, " + ("ALL PASS" if not fails else f"{len(fails)} FAIL: {fails}"), flush=True)
sys.exit(1 if fails or not ran else 0)
