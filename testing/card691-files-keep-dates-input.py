#!/usr/bin/env python3
"""Card 691: a date in a .csv keeps its month when the person picks another Locale, and in a copy. Real server, real typing.
  (before)  03/04/2026 in d.csv is 3 April: =MONTH(A2) typed beside it gives 4.
  (locale)  Settings > Locale: English (United States), Save. d.csv opened again: =MONTH(A2) typed anew still gives 4.
  (copy)    right-click d.csv in Drive > Make a copy: in the copy =MONTH(A2) gives 4 too.
  (new)     a .csv that is uploaded after the choice is read the American way: =MONTH(A2) gives 3.
  (refused) the server answers that it couldn't note the dates (that one answer is made up here; the server's own is in
            text_region_tests.rs): the person reads it, the choice stays and is saved by itself once the server can.
The uploads go through the server; the typing, the choice and the copy are real clicks and keys.
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card691-files-keep-dates-input.py
Exit 1 on any FAIL, 3 when the setup fails."""
import json, os, sys, time
from starbase_browser import session, _login
from starbase_ui import click_target, targets, wait_target

FAILS = []
H = "window.starsheets"
JS = {"Content-Type": "application/json"}
APRIL, MARCH = 46115, 46085
REFUSED = "Starbase couldn't note how the dates in your CSV and TSV files are read, so your choice isn't saved yet. Starbase tries again by itself."


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + f"{b}: {what}", str(d)[:300], flush=True)
    if not ok: FAILS.append(what)
    return ok


def need(ok, what, d=""):
    if not ok:
        print(f"INVALID {b}: setup: {what}", str(d)[:300], flush=True)
        sys.exit(3)
    return ok


def wait(p, fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        p.wait_for_timeout(400)  # not time.sleep: the made-up answer below needs the event loop
    return None


def call(p, expr): return json.loads(p.evaluate(f"async () => await {H}.wait({H}.{expr})"))
def state(p): return call(p, "state()").get("ok") or {}


def number(p, cell):
    r = call(p, f"run('selection.set',{json.dumps({'range': cell})})")
    need("ok" in r, "select " + cell, r)
    return (state(p).get("cell") or {}).get("number")


def snap(s, p, name):
    f = os.path.join(s.shots, f"c691f-{b}-{name}.png")
    p.screenshot(path=f)
    print("shot", f, flush=True)


def files(c):
    return {f["id"]: f["name"] for f in c.request.get(BASE + "/api/files").json()["files"]}


def upload(c, name):
    r = c.request.post(BASE + f"/api/files?folder={user}&name={name}&as_is=1", data=b"Due,Month\r\n03/04/2026,\r\n")
    need(r.ok, "upload " + name, r.status)
    return r.json()["id"]


def month(s, p, fid, cell, what, want):
    """Opens the file anew and types =MONTH(A2) in `cell`, clicked with the mouse."""
    # The server keeps a file open for ten seconds after the last one left; reading it again is what this is about.
    s.goto("/?test", page=p); time.sleep(16)
    s.goto(f"/?file={fid}&test", page=p)
    p.wait_for_function(f"!!{H}", timeout=180_000)
    need(wait(p, lambda: number(p, "A2"), 60), what + ": the file opens with a date", state(p).get("cell"))
    time.sleep(2)
    day = number(p, "A2")
    p.bring_to_front()
    p.keyboard.press("Enter"); time.sleep(1)  # closes "Heads up: every date is ambiguous, so it was read ..."
    p.mouse.click({"B": 154, "C": 218, "D": 282, "E": 347}[cell[0]], 198); time.sleep(1)
    p.keyboard.type("=MONTH(A2)", delay=80); time.sleep(0.8)
    snap(s, p, what + "-typed")
    p.keyboard.press("Enter"); time.sleep(1.5)
    got = number(p, cell)
    check((day, got) == ({4: APRIL, 3: MARCH}[want], want), f"{what}: 03/04/2026 is in month {want}", (day, got))
    snap(s, p, what)


def pick_locale(p, name):
    click_target(p, "account:avatar", button=3)
    need(wait_target(p, "settings:tab:This spreadsheet", 20), "Settings open")
    click_target(p, "settings:tab:This spreadsheet")
    wait_target(p, "settings:section:sheets.formats", 20)
    click_target(p, "settings:section:sheets.formats")
    wait_target(p, "select:set_locale", 20)
    click_target(p, "select:set_locale"); click_target(p, "select:set_locale:" + name)
    click_target(p, "settings:save")


def locale(c):
    v = ((c.request.get(BASE + "/api/me/settings").json().get("settings") or {}).get("sheets.formats") or {}).get("v")
    return (json.loads(v) if isinstance(v, str) else v or {}).get("locale")


b = os.environ.get("SBK_BROWSER") or "chromium"
with session(browser=b, verify_theme=False) as s:
    BASE = s.base
    user = f"c691f{str(int(time.time()))[-6:]}"
    r = s.owner_ctx().request.post(BASE + "/api/users", data=json.dumps({"username": user, "name": "P dates", "password": "bobpassword1"}), headers=JS)
    need(r.ok, "a fresh person", r.status)
    c = s.browser.new_context(viewport={"width": 1400, "height": 900}, locale="en-GB")
    _login(c, BASE, user, "bobpassword1")
    p = c.new_page()
    d = upload(c, "d.csv")
    month(s, p, d, "B2", "before", 4)
    # ---- the real choice
    pick_locale(p, "English (United States)")
    need(wait(p, lambda: locale(c) == 1, 20), "the account has the American Locale", locale(c))
    month(s, p, d, "C2", "after the choice", 4)
    # ---- Drive's own copy
    had = files(c)
    s.goto("/?test", page=p)
    p.wait_for_function(f"!!{H}", timeout=180_000)
    click_target(p, "item:d.csv", button=3)
    click_target(p, "Make a copy")
    new = need(wait(p, lambda: [i for i in files(c) if i not in had], 20), "Make a copy makes one")
    print("the copy is", files(c)[new[0]], flush=True)
    month(s, p, new[0], "D2", "the copy", 4)
    month(s, p, upload(c, "later.csv"), "B2", "uploaded after the choice", 3)
    # ---- the server can't note the dates: said, kept, saved later
    stop = [0]

    def answer(route):
        if route.request.method == "POST" and "sheets.formats" in (route.request.post_data or ""):
            stop[0] += 1
            return route.fulfill(status=503, content_type="application/json", body=json.dumps({"error": REFUSED}))
        return route.continue_()

    p.route("**/api/me/settings*", answer)
    pick_locale(p, "English (United Kingdom)")
    said = wait(p, lambda: state(p).get("message_bar"), 20)
    check(said == REFUSED, "a refused choice is told", (said, stop[0]))
    snap(s, p, "refused")
    check(locale(c) == 1, "the refused choice is not on the account", locale(c))
    p.unroute("**/api/me/settings*")
    check(wait(p, lambda: locale(c) == 0, 90) is True, "the choice is saved by itself once the server can", locale(c))
    month(s, p, d, "E2", "after the second choice", 4)
    c.close()
print("SUMMARY", "FAIL %d" % len(FAILS) if FAILS else "OK", flush=True)
sys.exit(1 if FAILS else 0)
