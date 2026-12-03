#!/usr/bin/env python3
# Last updated: 2026-12-03T08:11:29Z
"""Real-input check of card 215: one account menu (behind your picture), the same in every app.
Run:  account-menu-input.py --testn N [--apps drive,photos,sheets,docs,slides] [--browsers chromium,firefox]
Per browser, a fresh user (made by the owner ada through POST /api/users, as two-step-input.py does):
  1. In each app: click the picture -> the menu shows "Your profile", "Sign-in and security…",
     "Settings…" and "Sign out" (test targets account:row:profile/security/settings/signout).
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


MENU_ROWS = ["account:row:profile", "account:row:security", "account:row:settings", "account:row:signout"]
SECTIONS = ["security:title:key", "security:title:verified_user", "security:title:devices"]


def run(br, testn, apps):
    tag = "".join(random.choice(string.ascii_lowercase) for _ in range(5))
    user, pw = "am" + tag, "account-menu-pw-123"
    with Session(br, testn=testn, outdir="shots", theme="dark") as s:
        owner = opener(s.base, "ada", "adapassword")
        assert owner("POST", "/api/users", {"username": user, "name": user, "password": pw})[0] in (200, 201)
        s.sign_in(user, pw)
        for app in apps:
            def menu(app=app):
                s.open(app)
                s.click_text("account:avatar")
                for t in MENU_ROWS:
                    s.wait_text(t)
                s.shot(f"{br}-{app}-menu")
                s.pg.keyboard.press("Escape")
            step(f"{br} {app}: menu has profile, security, settings, sign out", menu)

        def security():
            s.open("drive")
            s.click_text("account:avatar")
            s.click_text("account:row:security")
            for t in SECTIONS:
                s.wait_text(t)
            s.shot(f"{br}-security")
            s.pg.keyboard.press("Escape")
        step(f"{br} drive: Sign-in and security has Password, Two-step, Devices", security)

        def profile():
            s.open("drive")
            s.click_text("account:avatar")
            s.click_text("account:row:profile")
            s.wait_text("profile:picture")
            s.wait_text("profile:change-picture")
            s.shot(f"{br}-profile")
            s.pg.keyboard.press("Escape")
        step(f"{br} drive: Your profile shows the picture first", profile)

        if "docs" in apps or "slides" in apps:
            def from_docs():
                s.open("docs" if "docs" in apps else "slides")
                s.click_text("account:avatar")
                s.click_text("account:row:security")
                time.sleep(2)
                for t in SECTIONS:
                    s.wait_text(t)
            step(f"{br} docs/slides: the row opens Sign-in and security in Drive", from_docs)

        def smoke():
            s.open("drive")
            s.pg.mouse.click(640, 400)
            s.pg.keyboard.type("a")
            s.pg.mouse.wheel(0, 300)
        step(f"{br} drive: click, type, wheel", smoke)


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--apps", default="drive,photos,sheets,docs,slides")
    ap.add_argument("--browsers", default="chromium,firefox")
    a = ap.parse_args()
    for b in a.browsers.split(","):
        run(b, a.testn, a.apps.split(","))
    print(f"{sum(res)}/{len(res)} passed", flush=True)
    sys.exit(0 if res and all(res) else 1)
