"""Shared steps for the kept journeys (testing/journeys/README.md). Built ONLY on the self-checking kit
(~/.claude/tools/starbase_ui.py): Session (theme proven on every open), s.click(expect=), s.unique, need_text/no_text.
No private click/login/wait helpers here: a step either uses the kit or talks to the server API/test hook directly.
"""
import json, subprocess, time
import starbase_ui as U
from starbase_ui import dig

CheckError = AssertionError


def check(cond, what, detail=""):
    """Raise (never print-and-continue): a journey is red at the first failed check."""
    if not cond:
        raise CheckError(f"{what}" + (f" ({str(detail)[:300]})" if detail != "" else ""))
    print(f"  ok: {what}", flush=True)


def api(s, method, path, data=None, raw=None):
    """Call the server API with the signed-in cookie. Returns (status, parsed-json-or-None)."""
    kw = {"headers": {"content-type": "application/json"}} if raw is None else {}
    if data is not None: kw["data"] = json.dumps(data)
    if raw is not None: kw["data"] = raw
    r = s.ctx.request.fetch(s.base + "/" + path.lstrip("/"), method=method, **kw)
    try: body = r.json()
    except Exception: body = None
    return r.status, body


def files(s):
    st, body = api(s, "GET", "api/files")
    check(st == 200, "GET api/files is 200", st)
    return body if isinstance(body, list) else (body or {}).get("files", [])


def typed(text, delay=90):
    """Real keyboard typing on the X display (works in the egui canvas)."""
    subprocess.run(["xdotool", "type", "--delay", str(delay), text], check=True)
    time.sleep(0.3)


def sign_out_and_in_ready(s):
    """True when the sign-in form is showing (the signed-out state)."""
    return bool(s.wait_for(lambda: s.pg.is_visible("#ss_username"), secs=20))


def smoke_main(s, click_xy, wheel_probe, type_check=None):
    """The standard smoke at an app's main screen: click into the content, (type), wheel-scroll; each asserted.
    wheel_probe() returns a number that must change after the wheel (a scroll offset, a row y)."""
    s.click_xy(*click_xy)
    if type_check: type_check()
    before = wheel_probe()
    s.pg.mouse.move(*click_xy); s.pg.mouse.wheel(0, 600); time.sleep(1.2)
    after = wheel_probe()
    check(before is not None and after is not None and abs(after - before) > 20, "wheel scrolls the main content", (before, after))


def new_folder(s, base):
    """Make a unique folder under ada's root; returns its path."""
    st, body = api(s, "POST", "api/folders?path=ada&name=" + U.urllib.parse.quote(s.unique(base)))
    check(st in (200, 201) and body and body.get("path"), "folder created", (st, body))
    return body["path"]


def q(x): return U.urllib.parse.quote(x, safe="")


def pick_files(s, paths, tries=3):
    """Drive: New menu -> "Upload file" -> answer the real file chooser. The menu row is checked as an EXACT hook target:
    a substring/DOM text check also finds the empty-folder button "Upload files" (target `empty:Upload files`), so the menu
    looked open when it was not (J03 Chromium flake). Every try opens the menu again unless the exact row is showing."""
    row = lambda: "Upload file" in (s.snapshot("targets") or {})
    # Playwright turns file-chooser interception on with an ASYNC protocol call that only goes out while the driver runs.
    # Registering the listener inside s.upload() right before the click raced it: the chooser sometimes opened as a real
    # native dialog (no event, New then dead). A listener held for the whole session, plus one idle spin, avoids that.
    if not getattr(s, "_chooser_armed", False):
        s.pg.on("filechooser", lambda c: None); s.pg.wait_for_timeout(500); s._chooser_armed = True
    for i in range(tries):
        if not s.wait_for(row, secs=0.5):
            s.click("New", expect=row)
        check(s.wait_for(row, secs=10), "New menu shows the Upload file row")
        try:
            s.upload(paths, target="Upload file", attempts=1); return
        except AssertionError as e:
            s.shot(f"upload-try-{i + 1}-failed")
    raise CheckError("file picker never opened after %d tries" % tries)


NEW_FILE_N = [0]


def new_file(s, kind, base):
    """Make a new file the way a person does since card 293 (steps 7-8): Drive's New popup (`?new=<kind>`, the page an old
    `?new=1` editor link redirects to), a typed unique name, Create. Returns the new file's id; the caller opens it with
    `?file=<id>&test`. kind: "sheet" or "doc"."""
    ext = {"sheet": ".xlsx", "doc": ".docx"}[kind]
    # Card 141: s.unique(base) is the same string for every call in one run.py process, so the 2nd Session of a process
    # (e.g. Firefox after Chromium) "created" a file with the 1st one's name and made() below returned the FIRST session's
    # file, whose A1 was already bold: its Ctrl+B correctly toggled bold OFF and J08 reported a "lost first key" (6 of 6).
    # Every call gets its own name (browser + counter) and only a file that did not exist before the Create counts.
    NEW_FILE_N[0] += 1
    name = s.unique(f"{base}-{getattr(s, 'br', 'x')}{NEW_FILE_N[0]}")
    before = {f.get("id") for f in files(s)}
    s.open("drive", path=f"/?new={kind}&test")
    tg = lambda: s.snapshot("targets") or {}
    check(s.wait_for(lambda: "new:create" in tg(), secs=20), f"Drive's New popup opened for a {kind}", sorted(tg())[:20])
    s.click_text("new:name"); s.key("Control+a"); s.pg.keyboard.type(name); time.sleep(0.8)
    s.click_text("new:create")
    made = lambda: next((f for f in files(s) if f.get("name") == name + ext and f.get("id") not in before), None)
    check(s.wait_for(made, secs=30), f"Create made {name}{ext} on the server")
    time.sleep(2)
    for pg in list(s.ctx.pages):  # Create opens the new file in a new tab: the journey reopens it in its own page
        if pg is not s.pg: pg.close()
    s.pg.bring_to_front()  # (the J08 Ctrl+B failure was not this: see the card 141 note above)
    return made()["id"]
