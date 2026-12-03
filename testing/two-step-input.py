#!/usr/bin/env python3
# Last updated: 2026-12-01T09:40:00Z
"""Real-input check of two-step sign-in (PR #134), Chromium + Firefox.
Run:  two-step-input.py --testn N      (ships itself to CT105 and runs under xvfb)
Per browser, a fresh user U1: turn on from the account menu (QR secret read from the response, code typed),
sign out, sign in with the typed code form, sign in with a backup code, the same backup code refused a 2nd time,
wrong code refused when turning off, user turns it off, password-only sign-in works. Fresh user U2 with two-step on:
the owner (ada) clicks Settings > People > Turn off for U2; U2 then signs in with the password alone.
Smoke (card 109): in Drive as owner, click, type in search and wheel-scroll the main content."""
import os, sys, time, json, random, string, urllib.request, http.cookiejar
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui
from starbase_ui import Session, totp
res = []
def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
def typ(t): ui.subprocess.run(["xdotool", "type", "--delay", "60", t]); time.sleep(0.5)

def opener(base, user, pw):
    op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    def call(m, path, d=None):
        rq = urllib.request.Request(base + path, method=m, data=json.dumps(d).encode() if d is not None else None, headers={"content-type": "application/json"})
        try: r = op.open(rq); return r.status, r.read()
        except urllib.error.HTTPError as e: return e.code, b""
    st, _ = call("POST", "/api/login", {"username": user, "password": pw}); assert st == 200, f"login {user} {st}"
    return call

def sec_clip(s):
    """The Sign-in and security window's visible scroll box (hook targets security:view:min/max): click_text
    wheel-scrolls a target inside it first, like a person, instead of clicking below the fold."""
    tg = (s.snapshot() or {}).get("targets") or {}
    a, b = tg.get("security:view:min"), tg.get("security:view:max")
    assert a and b, "security:view:min/max targets missing: is the Sign-in and security window open?"
    return (a[0], a[1] + 4, b[0], b[1] - 4)

def next_step(): time.sleep(31 - time.time() % 30 + 0.5)

def run(br, testn):
    tag = "".join(random.choice(string.ascii_lowercase) for _ in range(5)); u1, u2, PW = "tf" + tag, "tg" + tag, "twostep-pw-123"
    with Session(br, testn=testn, outdir="shots", theme="dark") as s:
        owner = opener(s.base, "ada", "adapassword")
        for old in json.loads(owner("GET", "/api/users")[1] or b"[]"):  # earlier runs' users make the People dialog taller than the window
            n = old.get("username", "") if isinstance(old, dict) else str(old)
            if n[:2] in ("tf", "tg") and len(n) == 7: owner("DELETE", "/api/users?username=" + n)
        for u in (u1, u2): assert owner("POST", "/api/users", {"username": u, "name": u, "password": PW})[0] in (200, 201)
        cap = {}
        def onresp(r):
            try:
                if "/2fa/start" in r.url: cap["secret"] = r.json()["secret"]
                if "/2fa/on" in r.url and r.status == 200: cap["codes"] = r.json()["backup_codes"]
                if "/2fa/off" in r.url: cap.setdefault("off", []).append(r.status)
            except Exception as e: print("resp", e)
        s.pg.on("response", onresp)
        s.sign_in(u1, PW); s.open("drive")
        s.click_text("account:avatar"); s.click_text("Sign-in and security…"); s.wait_text("2fa:turn-on"); s.shot(f"{br}-1-dialog")
        s.click_text("2fa:turn-on", clip=sec_clip(s)); s.pg.wait_for_timeout(1500); s.wait_text("2fa:confirm"); s.shot(f"{br}-2-qr")
        sec = cap["secret"]; s.click_text("2fa:code", clip=sec_clip(s)); typ(totp(sec)); s.click_text("2fa:confirm", clip=sec_clip(s))
        for _ in range(50):
            if cap.get("codes"): break
            s.pg.wait_for_timeout(200)
        codes = cap.get("codes") or []; rec("turn on shows 10 backup codes", len(codes) == 10); s.shot(f"{br}-3-codes"); s.click_text("2fa:done")
        def out(): s.ctx.request.post(s.base + "/api/logout"); s.ctx.clear_cookies()
        def form(code, user=u1, pw=PW):
            pg = s.pg; pg.goto(s.base + "/?test", wait_until="commit")
            pg.wait_for_selector("#ss_username", state="visible", timeout=90000)
            pg.click("#ss_username"); pg.keyboard.type(user, delay=30); pg.click("#ss_password"); pg.keyboard.type(pw, delay=30); pg.keyboard.press("Enter")
            pg.wait_for_selector("#ss_code", state="visible", timeout=15000)
            if code is None: s.shot(f"{br}-4-code-asked"); return None
            pg.click("#ss_code"); pg.keyboard.type(code, delay=30); pg.keyboard.press("Enter"); time.sleep(3)
            return s.signed_in()
        out(); form(None); next_step()
        rec("totp code signs in", form(totp(sec))); out()
        rec("backup code signs in", form(codes[0])); out()
        rec("same backup code refused 2nd time", form(codes[0]) is False); next_step()
        ok = form(totp(sec))
        if not ok: next_step(); ok = form(totp(sec))
        rec("totp sign-in for turn-off", ok)
        s.open("drive"); s.click_text("account:avatar"); s.click_text("Sign-in and security…"); s.wait_text("2fa:turn-off")
        s.click_text("2fa:code", clip=sec_clip(s)); typ("000000"); s.click_text("2fa:turn-off", clip=sec_clip(s)); s.pg.wait_for_timeout(2500)
        rec("wrong code refused when turning off", cap.get("off") and cap["off"][-1] >= 400, cap.get("off")); s.shot(f"{br}-5-wrong-off")
        s.pg.wait_for_timeout(int((31 - time.time() % 30) * 1000)); s.click_text("2fa:code", clip=sec_clip(s)); s.key("ctrl+a"); typ(totp(sec)); s.click_text("2fa:turn-off", clip=sec_clip(s)); s.pg.wait_for_timeout(2500)
        rec("user turns two-step off", cap["off"][-1] == 200, cap["off"]); s.shot(f"{br}-6-off")
        out(); s.sign_in(u1, PW); rec("password-only sign-in after off", s.signed_in()); out()
        # owner turns off U2's two-step
        c2 = opener(s.base, u2, PW); st, b = c2("POST", "/api/me/2fa/start", {}); sec2 = json.loads(b)["secret"]
        assert c2("POST", "/api/me/2fa/on", {"code": totp(sec2)})[0] == 200
        rec("U2 two-step on: password alone no longer enough", opener_ok(s.base, u2, PW) is False)
        s.sign_in("ada", "adapassword"); s.open("drive"); time.sleep(2)
        tg = lambda: (s.snapshot() or {}).get("targets") or {}
        s.click_text("account:avatar"); s.click_text("People…"); key = f"people:2fa-off:{u2}"
        s.wait_for(lambda: key in tg(), secs=15)
        for _ in range(8):  # the list grows with every run: wheel-scroll the dialog until the link is on screen
            if key in tg() and tg()[key][1] < 740: break
            s.pg.mouse.move(640, 400); s.pg.mouse.wheel(0, 300); time.sleep(0.6)
        s.shot(f"{br}-7-people")
        s.click_text(key); time.sleep(2.5); s.shot(f"{br}-8-people-after")
        rec("owner Turn off link gone for U2", key not in tg())
        rec("U2 signs in with password alone after owner turn-off", opener_ok(s.base, u2, PW) is True)
        # smoke: main content
        s.open("drive"); time.sleep(2)
        sq = lambda: ((s.snapshot() or {}).get("home") or {}).get("search")
        s.click_text("drive:search"); s.pg.keyboard.type("zzqq", delay=30); time.sleep(1.2)
        rec("smoke: click focused Drive search and typing reached it", sq() == "zzqq", repr(sq()))
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Delete"); time.sleep(0.8)
        rec("smoke: search cleared again", sq() == "", repr(sq()))
        s.pg.mouse.move(640, 450); s.pg.mouse.wheel(0, 300); time.sleep(0.5); rec("smoke: wheel over content did not break the app", s.signed_in())

def opener_ok(base, user, pw):
    """True when a password-only login can read /api/users."""
    try:
        c = opener(base, user, pw); return c("GET", "/api/users")[0] == 200
    except AssertionError: return False

def main():
    a = sys.argv; testn = int(a[a.index("--testn") + 1])
    for br in ("chromium", "firefox"):
        for attempt in (1, 2):  # a UI-timing flake gets one retry; the failed attempt is printed, not hidden
            n0 = len(res)
            try: run(br, testn)
            except Exception as e: rec(f"{br} run (attempt {attempt})", False, f"{type(e).__name__}: {str(e)[:300]}")
            if all(res[n0:]): break
            if attempt == 1: print("retrying", br, flush=True)
        
        print("DONE", br, flush=True)
    sys.exit(0 if all(res) else 1)

if __name__ == "__main__":
    if "--remote" in sys.argv: sys.argv.remove("--remote"); main()
    else:
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/v134-2fa", shots_to=os.path.expanduser("~/.cache/starbase-shots/v134")))
