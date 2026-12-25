#!/usr/bin/env python3
# Last updated: 2026-12-03T08:11:29Z
"""Real-input check of card 215: one account menu (behind your picture), the same in every app.
Run:  account-menu-input.py --testn N [--apps drive,photos,sheets,docs,slides] [--browsers chromium,firefox]
Per browser, a fresh user (made by the owner ada through POST /api/users, as two-step-input.py does):
  1. In each app: click the picture -> the menu shows "Your profile", "Sign-in and security…",
     "Settings…", "About Starbase" and "Sign out" (test targets account:row:profile/security/settings/about/signout).
  2. Drive: "Sign-in and security…" opens ONE window with the three sections (targets
     security:title:key, security:title:verified_user, security:title:devices); ✕ closes it.
  3. Drive: "Your profile" opens the profile window with the picture first
     (profile:picture, profile:change-picture) then name and colour.
  4. Docs/Slides: the row still goes to Drive (card 217 moves it over the document), and Drive opens
     "Sign-in and security" from ?account=security.
  5. Smoke (card 109): click, type in search and wheel-scroll Drive's main content.
Shots: shots/<browser>-<app>-menu.png, <browser>-security.png, <browser>-profile.png (LOOK at them against
~/.cache/starbase-briefs/mock-215-after.png)."""
import argparse, json, os, random, string, sys, time, urllib.request, http.cookiejar
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session

res = []


def rec(name, ok, detail=""):
    res.append(bool(ok))
    print(("PASS " if ok else "FAIL ") + name, detail, flush=True)


def opener(base, user, pw):
    op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))

    def call(method, path, data=None):
        rq = urllib.request.Request(base + path, method=method, data=json.dumps(data).encode() if data is not None else None,
                                    headers={"content-type": "application/json"})
        try:
            r = op.open(rq)
            return r.status, r.read()
        except urllib.error.HTTPError as e:
            return e.code, b""

    st, _ = call("POST", "/api/login", {"username": user, "password": pw})
    assert st == 200, f"login {user} {st}"
    return call


def step(name, fn):
    try:
        fn()
        rec(name, True)
    except Exception as e:  # one failing step must not hide the others
        rec(name, False, repr(e)[:200])


MENU_ROWS = ["account:row:profile", "account:row:security", "account:row:settings", "account:row:about", "account:row:signout"]
SECTIONS = ["security:title:key", "security:title:verified_user", "security:title:devices"]
PATHS = {"photos": "/?app=photos&test", "kanban": "/?app=kanban&test", "notes": "/?app=notes&test"}


def need(s, t, secs=30):
    """wait_text that FAILS when the target never shows (wait_text alone only returns False)."""
    assert s.wait_text(t, secs), f"{t!r} never showed"


def sec_clip(s):
    """The Sign-in and security window's visible scroll box (hook targets security:view:min/max): click_text
    wheel-scrolls a target inside it first, like a person, instead of clicking below the fold."""
    tg = (s.snapshot() or {}).get("targets") or {}
    a, b = tg.get("security:view:min"), tg.get("security:view:max")
    assert a and b, "security:view:min/max targets missing: is the Sign-in and security window open?"
    return (a[0], a[1] + 4, b[0], b[1] - 4)

def make_device(base, user, pw, name):
    """A real desktop-app device for `user` (start, approve from a signed-in browser session with an
    Origin, poll for the token, as devices.rs describes). Returns call(method, path) using its Bearer token."""
    def req(m, path, d=None, hdr=None, op=urllib.request.urlopen):
        h = {"content-type": "application/json", **(hdr or {})}
        rq = urllib.request.Request(base + path, method=m, data=json.dumps(d).encode() if d is not None else None, headers=h)
        try: r = op(rq); return r.status, json.loads(r.read() or b"{}")
        except urllib.error.HTTPError as e: return e.code, {}
    st, start = req("POST", "/api/devices/start", {"name": name}); assert st == 200, f"devices/start {st}"
    jar = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    assert req("POST", "/api/login", {"username": user, "password": pw}, op=jar.open)[0] == 200
    st, _ = req("POST", "/api/devices/approve", {"code": start["user_code"], "allow": True}, {"origin": base.rstrip("/")}, op=jar.open)
    assert st == 200, f"devices/approve {st}"
    st, got = req("POST", "/api/devices/poll", {"device_code": start["device_code"]}); assert got.get("token"), f"devices/poll {st} {got}"
    bearer = {"authorization": "Bearer " + got["token"]}
    return lambda m, path: req(m, path, hdr=bearer)[0]

def go(s, app):
    s.open(app, path=PATHS.get(app))


def rows_in_order(s, owner):
    tg = s.snapshot().get("targets") or {}
    want = MENU_ROWS[:3] + (["account:row:people"] if owner else []) + MENU_ROWS[3:]
    missing = [t for t in want if t not in tg]
    assert not missing, f"rows missing {missing}"
    assert owner == ("account:row:people" in tg), f"People row shown={('account:row:people' in tg)} for owner={owner}"
    ys = [tg[t][1] for t in want]
    assert ys == sorted(ys), f"rows out of order {list(zip(want, ys))}"


def run(br, testn, apps, theme, widths):
    tag = "".join(random.choice(string.ascii_lowercase) for _ in range(5))
    user, pw, pw2 = "am" + tag, "account-menu-pw-123", "account-menu-pw-456"
    with Session(br, testn=testn, outdir="shots", theme=theme) as s:
        owner = opener(s.base, "ada", "adapassword")
        assert owner("POST", "/api/users", {"username": user, "name": user, "password": pw})[0] in (200, 201)
        # Owner: People row present (one app is enough; the rows come from one function).
        s.sign_in("ada", "adapassword")
        def owner_rows():
            go(s, "drive"); s.click_text("account:avatar"); need(s, "account:row:signout"); rows_in_order(s, True)
            s.pg.keyboard.press("Escape")
        step(f"{br}/{theme} owner: People row between Settings and Sign out", owner_rows)
        s.click_text("account:avatar"); s.click_text("account:row:signout"); time.sleep(3)
        s.sign_in(user, pw)
        for app in apps:
            def menu(app=app):
                go(s, app)
                for w in widths:
                    s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
                    s.click_text("account:avatar")
                    need(s, "account:row:signout")
                    rows_in_order(s, False)
                    s.shot(f"{br}-{theme}-{app}-{w}-menu")
                    s.pg.keyboard.press("Escape"); time.sleep(0.5)
                s.pg.set_viewport_size({"width": 1280, "height": 800})
            step(f"{br}/{theme} {app}: menu rows + order at {widths}", menu)

        def security():
            go(s, "drive")
            s.click_text("account:avatar")
            s.click_text("account:row:security")
            for t in SECTIONS:
                need(s, t)
            s.shot(f"{br}-{theme}-security")
            s.pg.keyboard.press("Escape")
        step(f"{br}/{theme} drive: Sign-in and security has Password, Two-step, Devices", security)

        def profile():
            go(s, "drive")
            s.click_text("account:avatar")
            s.click_text("account:row:profile")
            need(s, "profile:picture")
            need(s, "profile:change-picture")
            tg = s.snapshot()["targets"]
            assert tg["profile:picture"][1] < tg["profile:change-picture"][1], "picture is not first"
            s.shot(f"{br}-{theme}-profile")
            s.pg.keyboard.press("Escape"); time.sleep(0.5)
            assert "profile:picture" not in (s.snapshot().get("targets") or {}), "Escape did not close Your profile"
        step(f"{br}/{theme} drive: Your profile shows the picture first", profile)

        if theme == "dark":
            def devices_and_password():
                dev = "test-device-" + user  # a real desktop-app device (a browser login is not one)
                other = make_device(s.base, user, pw, dev)
                assert other("GET", "/api/users") == 200, "the new device cannot use the API"
                go(s, "drive"); s.click_text("account:avatar"); need(s, "account:row:security", 10)
                s.click_text("account:row:security"); need(s, "security:title:devices")
                rm = f"devices:remove:{dev}"
                first = s.snapshot()["targets"][rm]
                s.click_text(rm, clip=sec_clip(s))
                # The link turns into "Click again to remove" (wider, so its box moves): wait for that, not a timer.
                for _ in range(40):
                    if (s.snapshot()["targets"].get(rm) or first) != first: break
                    time.sleep(0.25)
                else: raise AssertionError("Remove did not arm (no 'Click again to remove')")
                s.click_text(rm, clip=sec_clip(s))
                for _ in range(40):
                    if rm not in s.snapshot()["targets"]: break
                    time.sleep(0.25)
                else: raise AssertionError("the device row is still listed after the second Remove click")
                assert other("GET", "/api/users") == 401, "the other device is still signed in after Remove"
                # Password: the first field has focus when the window opens.
                s.pg.keyboard.press("Escape"); time.sleep(0.5)
                # Escape closes the window (it did not before 2026-12-03: the avatar click then hit the backdrop).
                assert "security:view:min" not in (s.snapshot().get("targets") or {}), "Escape did not close Sign-in and security"
                s.click_text("account:avatar"); need(s, "account:row:security", 10)
                s.click_text("account:row:security"); need(s, "security:title:key"); time.sleep(1)
                for txt, k in ((pw, "Tab"), (pw2, "Tab"), (pw2, "Enter")):
                    s.pg.keyboard.type(txt); s.pg.keyboard.press(k); time.sleep(0.3)
                time.sleep(2)
                opener(s.base, user, pw2)  # asserts 200
                s.pg.keyboard.press("Escape")
            step(f"{br} security: Remove signs the other device out; password changes", devices_and_password)

        if "docs" in apps or "slides" in apps:
            def from_docs():
                go(s, "docs" if "docs" in apps else "slides")
                s.click_text("account:avatar")
                s.click_text("account:row:security")
                # Docs/Slides send the browser to Drive's address; the test hook needs `test`, which that
                # address drops, so assert the address and reopen it with &test added (rules: re-add it).
                s.pg.wait_for_url("**/?account=security*", timeout=20000)
                s.pg.goto(s.base + "/?account=security&test", wait_until="commit")
                # Now on Drive: query Drive's test hook, not the Docs one the session opened with.
                s.hookname = "starsheets"
                time.sleep(2)
                ok = s.wait_text(SECTIONS[0], 30)
                if not ok:
                    print("from_docs probe: url", s.pg.url, "targets", sorted(k for k in s.snapshot().get("targets", {}) if k.startswith(("account", "security", "profile")))[:20], flush=True)
                    s.shot(f"{br}-{theme}-from-docs-fail")
                for t in SECTIONS:
                    need(s, t)
            step(f"{br}/{theme} docs/slides: the row opens Sign-in and security in Drive", from_docs)

        def smoke():
            go(s, "drive")
            s.click_text("workspace:search")
            s.pg.keyboard.type("zq"); time.sleep(1.5)
            got = s.snapshot("home.search")
            assert got and "zq" in str(got), f"typing in search had no effect: {got!r}"
            s.pg.keyboard.press("Escape")
            # Wheel: Drive has no scroll value in the hook and a fresh user has no files, so wheel the Sheets
            # grid (always scrollable) and require the picture to change.
            go(s, "sheets"); time.sleep(2)
            before = s.pg.screenshot()
            s.pg.mouse.move(640, 450); s.pg.mouse.wheel(0, 600); time.sleep(1.5)
            assert s.pg.screenshot() != before, "wheel-scroll changed nothing"
        step(f"{br}/{theme} drive: click+type in search, sheets: wheel", smoke)

        def signout():
            go(s, "drive"); s.click_text("account:avatar"); s.click_text("account:row:signout"); time.sleep(3)
            assert s.pg.locator("input[type=password]").count() > 0 or not s.signed_in(), "still signed in after Sign out"
        step(f"{br}/{theme} Sign out goes to the sign-in page", signout)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--apps", default="drive,photos,kanban,notes,sheets,docs,slides")
    ap.add_argument("--browsers", default="chromium,firefox")
    ap.add_argument("--themes", default="dark,light")
    ap.add_argument("--widths", default="1280,960,640")
    a = ap.parse_args()
    for b in a.browsers.split(","):
        for th in a.themes.split(","):
            run(b, a.testn, a.apps.split(","), th, [int(w) for w in a.widths.split(",")])
    print(f"{sum(res)}/{len(res)} passed", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    # Ships itself to the browser box (CT105 or the FW16) and runs under xvfb, like two-step-input.py.
    if "--remote" in sys.argv: sys.argv.remove("--remote"); main()
    else:
        import starbase_ui as ui
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/v215-menu",
                                 shots_to=os.path.expanduser("~/.cache/starbase-shots/b215")))
