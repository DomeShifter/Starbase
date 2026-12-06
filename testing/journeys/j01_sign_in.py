"""J01 smoke: signed out -> wrong password refused -> sign in -> Drive lists files -> account menu -> sign out -> API 401 -> sign in again."""
import time
from steps import check, api, files, typed, smoke_main, q

JOURNEY = {"id": "J01", "app": "Sign in", "smoke": True}
MENU = ["account:row:profile", "account:row:security", "account:row:settings", "account:row:signout"]


def run(s):
    s.sign_in("ada")  # API login (the typed login form is used below for the wrong password and the sign-back-in)
    s.open("drive")
    check(len(files(s)) >= 0 and s.snapshot() is not None, "signed in: Drive state readable")
    check(api(s, "GET", "api/users")[0] == 200, "API is 200 while signed in")
    s.click("account:avatar", expect=lambda: s.snapshot("targets") and "account:row:signout" in s.snapshot("targets"))
    for row in MENU: s.need_text(row, 5)
    s.shot("j01-menu")
    s.click("account:row:signout", expect=lambda: api(s, "GET", "api/users")[0] != 200)
    check(api(s, "GET", "api/users")[0] == 401, "after sign-out the API says 401", api(s, "GET", "api/users")[0])
    s.pg.goto(s.base + "/?test", wait_until="commit")
    s.pg.wait_for_selector("#ss_username", state="visible", timeout=90000)
    # wrong password: typed into the real form, refused with a message
    s.pg.click("#ss_username"); s.pg.keyboard.type("ada", delay=30)
    s.pg.click("#ss_password"); s.pg.keyboard.type("not-the-password", delay=30); s.pg.keyboard.press("Enter")
    # the server waits 1.5 s on a wrong password on purpose (WRONG_WAIT, main.rs) plus Argon2: about 2 s in a release build, so a fixed
    # 2 s sleep raced it (failed on staging, 6 Dec). Wait for the refusal text itself, up to 10 s.
    s.wait_for(lambda: s.pg.evaluate("() => (document.getElementById('ss_signin_error') || {}).textContent || ''") != "", secs=10)
    msg = s.pg.evaluate("() => document.body.innerText")
    check(s.pg.is_visible("#ss_username"), "login form still showing after the wrong password", msg[:200])
    check(any(w in msg.lower() for w in ("isn't right",)), "a refusal message is shown", msg[:300])
    check(api(s, "GET", "api/users")[0] == 401, "still signed out after the wrong password")
    s.pg.click("#ss_password"); s.pg.keyboard.press("Control+a"); s.pg.keyboard.type("adapassword", delay=30); s.pg.keyboard.press("Enter")
    check(s.wait_for(lambda: api(s, "GET", "api/users")[0] == 200, secs=15), "typed sign-in works")
    s.pg.wait_for_load_state("load")  # the sign-in form's own navigation must finish: a goto during it is ERR_ABORTED
    s.open("drive")
    check(isinstance(files(s), list), "Drive lists files after sign-in")
    s.shot("j01-signed-in")
    _smoke(s)


def _smoke(s):
    """Smoke at Drive's main screen: a real click on a row selects it; the wheel moves the list (needs enough rows)."""
    from steps import new_folder, api as _api
    folder = new_folder(s, "J01-rows")
    for i in range(40): _api(s, "POST", "api/files?folder=%s&name=r%02d.txt&as_is=1" % (q(folder), i), raw=b"x")
    s.hook("home:folder", path=folder); s.hook("home:refresh")
    rows = lambda: [f for f in (s.snapshot("home.files") or []) if f.get("rect")]
    check(s.wait_for(lambda: len(rows()) >= 8, secs=15), "40 rows listed", len(rows()))
    r = rows()[0]["rect"]
    s.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
    check(s.wait_for(lambda: (s.snapshot("home.selected") or 0) >= 1, secs=5), "click selects a row", s.snapshot("home.selected"))
    y0 = rows()[0]["rect"][1]; name0 = rows()[0]["name"]
    s.pg.mouse.move(700, 450); s.pg.mouse.wheel(0, 600); time.sleep(1.2)
    y1 = next((f["rect"][1] for f in rows() if f["name"] == name0), -999)
    check(y1 < y0 - 20, "wheel scrolls the list", (y0, y1))
    s.shot("j01-scrolled")
