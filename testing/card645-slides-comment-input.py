#!/usr/bin/env python3
"""Card 645, real input: in Slides a comment being typed is never lost. Judged by the comments in the deck, the
slideshow, full screen and the text on the slides, so that it also runs against a build without the window.
Args: BASE_URL --browser chromium|firefox [--shots DIR]. Needs starbase_ui.py (~/.claude/tools)."""
import json, os, subprocess, sys, time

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
    if "tool:Add comment (Ctrl+Alt+M)" in tgts(s):
        s.click_text("tool:Add comment (Ctrl+Alt+M)")
    else:
        s.hook("app.dialog", id="comment")
    time.sleep(1)


def type_(s, t): s.pg.keyboard.type(t, delay=25); time.sleep(0.5)


def plain(s):
    """The server's own address: localhost, which the session opens, counts as a secure page and has another clipboard."""
    s.base = base


def is_plain(s):
    check("control: the page is plain http", s.pg.evaluate("window.isSecureContext") is False)


def clipboard():
    return subprocess.run(["xclip", "-o", "-selection", "clipboard"], capture_output=True, text=True, timeout=10).stdout


def right_taken_away(how, body, only):
    """bob writes a comment; ada takes his right to edit away meanwhile."""
    with U.Session(br, base=base, outdir="shots", theme="light") as s:
        plain(s)
        s.sign_in("bob")
        ada = s.pw.request.new_context(base_url=base, extra_http_headers={"content-type": "application/json"})

        def call(path, data):
            r = ada.post(path, data=json.dumps(data))
            assert r.status in (200, 201), f"{path}: {r.status} {r.text()[:200]}"
            return r
        call("/api/login", {"username": "ada", "password": "adapassword"})
        fid = call(f"/api/new?kind=slides&name={s.unique('c645')}&folder=&token=c{time.time_ns()}", {}).json()["id"]
        share = f"/api/files/{fid}/sharing"
        call(share, {"people": {"bob": "edit"}})
        s.pg.set_viewport_size({"width": 1200, "height": 600})
        s.open("slides", path=f"/slides/?file={fid}&test"); time.sleep(3)
        is_plain(s)
        view = lambda: (s.snapshot() or {}).get("shell", {}).get("viewOnly")
        check(f"8 {how}: control: bob may edit", view() is False, view())
        toolbar(s); type_(s, "bobs own words")
        call(share, body)
        check(f"8 {how}: the page is view-only soon", s.wait_for(view, 25))
        if only: s.shot(f"{br}-8-{how}-open")
        s.key("Escape"); time.sleep(0.5)
        check(f"8 {how}: control: Esc closed the window", win(s).get("open") is False and win(s).get("kept") == 1, win(s))
        s.click_text("tool:Add comment (Ctrl+Alt+M)"); time.sleep(1)
        check(f"8 {how}: Comment again shows the text", win(s).get("open") is True and win(s).get("text") == "bobs own words", win(s))
        s.shot(f"{br}-8-{how}-again")
        subprocess.run(["xclip", "-selection", "clipboard"], input=b"stale", check=True)
        s.key("ctrl+a"); s.key("ctrl+c"); time.sleep(1)
        check(f"8 {how}: it can be picked and copied", clipboard() == "bobs own words", clipboard())
        s.pg.keyboard.press("Control+Enter"); time.sleep(1)
        at = tgts(s).get("comment:send")
        if at: s.click_xy(*at)
        time.sleep(1)
        check(f"8 {how}: it can't be sent, no show", bool(at) and comments(s) == [] and not show(s) and win(s).get("text") == "bobs own words", (comments(s), win(s)))
        s.key("Escape"); time.sleep(0.5)
        s.pg.keyboard.press("Control+Alt+m"); time.sleep(1)
        check(f"8 {how}: the key shows it too", win(s).get("text") == "bobs own words", win(s))
        ada.dispose()


with U.Session(br, base=base, outdir="shots", theme="light") as s:
    plain(s)
    s.sign_in("ada")
    s.pg.on("dialog", on_dialog)
    fresh(s)
    is_plain(s)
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
        before = dump(s)
        toolbar(s); type_(s, "held")
        s.pg.keyboard.down("Control"); s.pg.keyboard.down("Enter"); time.sleep(0.3)
        s.pg.keyboard.up("Control")
        for _ in range(6): s.pg.keyboard.down("Enter"); time.sleep(0.05)
        s.pg.keyboard.up("Enter"); time.sleep(0.7)
        check("9 Ctrl let go before Enter: sent, no new lines on the slide", dump(s) == before and "held" in comments(s), (dump(s)[:200], comments(s)))
        s.key("Return"); time.sleep(0.5)
        check("9 control: Enter pressed again is a new line", dump(s) != before)
        s.key("Escape"); s.key("Escape")

        toolbar(s); type_(s, "twice")
        s.pg.keyboard.press("Control+Enter"); time.sleep(0.15); s.pg.keyboard.press("Control+Enter"); time.sleep(1.5)
        check("10 Ctrl+Enter twice: one comment, no show, no full screen", comments(s).count("twice") == 1 and not show(s), comments(s))
        end_show(s)

        s.pg.keyboard.press("Control+Enter"); time.sleep(1.5)
        check("6 with the window closed Ctrl+Enter starts the show", bool(s.snapshot("showing")))
        end_show(s)
        ours = True
if ours:
    with U.Session(br, base=base, outdir="shots", theme="dark") as s:
        plain(s)
        s.sign_in("ada")
        s.pg.on("dialog", on_dialog)
        fresh(s)
        s.hook("insert.textBox", text="Tea in the garden shed")
        toolbar(s); type_(s, "in the dark")
        check("dark: the line names the text box", win(s).get("object") == 'the text box "Tea in the garden shed"', win(s))
        s.shot(f"{br}-open-dark")
        s.key("Escape"); toolbar(s); s.shot(f"{br}-back-dark")
        s.click_text("comment:cancel"); time.sleep(0.5)
        r = s.hook("insert.textBox", text="W" * 60); time.sleep(0.5)
        box = r.get("id") or (r.get("result") or {}).get("id")
        toolbar(s)
        for i in range(30): s.pg.keyboard.type(str(i)); s.pg.keyboard.press("Enter")
        s.key("Escape"); toolbar(s)
        s.hook("edit.delete", ids=[box]); time.sleep(1)
        at = tgts(s)
        top = at["comment:cross"][1] - 42; bottom = 2 * at["comment:window"][1] - top  # the cross: 24 + 36 / 2 under the edge
        check("11 long text and both messages: the whole window is in view", "comment:on-slide" in at and top >= 0 and bottom <= 600, (top, bottom))
        print(f"FACT 11 window from {top} to {bottom} of 600", flush=True)
        s.shot(f"{br}-11-low")
    right_taken_away("viewer", {"people": {"bob": "view"}}, True)
    right_taken_away("removed", {"people": {"bob": "remove"}}, False)
print(f"{ran} checks, " + ("ALL PASS" if not fails else f"{len(fails)} FAIL: {fails}"), flush=True)
sys.exit(1 if fails or not ran else 0)
