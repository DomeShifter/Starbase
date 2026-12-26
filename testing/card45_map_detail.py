#!/usr/bin/env python3
"""Card 45: "Map detail" in Settings > Photos and on the map in Places, with a real mouse and two people.
Needs testing/map_release_server.py running beside the test server, a debug build of the server and
SSTEST_ENV='-e STARBASE_MAP_DIR=/folder-with-Cities -e STARBASE_CHECK_MAP_RELEASES=http://HOST:PORT'.
Run:  testing/card45_map_detail.py --testn N HOST:PORT [browsers]     (shots in ~/.cache/starbase-shots/c45b)
 1. The round button opens "Map detail" in Places; Escape closes it; a click on it doesn't move the map.
 2. Towns: Download, Stop, Continue; when it is done the map changes by itself, also for bob, who touches nothing.
 3. The release server away: the download says so and keeps what is here; Continue finishes it; Towns is in Villages.
 4. Settings shows the same; Remove asks first, then the map is Cities again.
 5. bob sees what is in use and no button; the server refuses his request.
Exit 1 on any FAIL."""
import copy, os, sys, time, urllib.request
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, set_theme, ship_and_run

SEEDS = ["gps"]
FAILS = []
POST = """async ([what, id]) => (await fetch('api/photos/map/' + what, {method: 'POST', headers: {'Content-Type': 'application/json'},
  body: JSON.stringify({id})})).status"""


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def ctl(base, q):
    return int(urllib.request.urlopen(f"{base}/ctl?{q}", timeout=10).read())


def second(s, user):
    """Another person in a window of their own."""
    o = copy.copy(s)
    o.ctx = s.b.new_context(viewport={"width": 1280, "height": 800}); set_theme(o.ctx, False)
    o.pg, o.user, o.theme = o.ctx.new_page(), None, None
    return o.sign_in(user).open("drive")


class Page:
    def __init__(self, s, pictures=True):
        self.s = s
        s.hook("home:photos", on=True); time.sleep(2)
        s.click_text("photos:menu:view:places")
        s.wait_for(lambda: self.map().get("stacks" if pictures else "loaded"), 60)

    def map(self):
        return self.s.snapshot("home.photos.map") or {}

    def fine(self):
        return self.map().get("fine") or {}

    def detail(self):
        return self.map().get("detail") or {}

    def row(self, name, d=None):
        return next((r for r in (d or self.detail()).get("rows", []) if r["name"] == name), {})

    def buttons(self, name):
        return [b[0] for b in self.row(name).get("buttons", []) if b[1]]

    def press(self, name, what):
        self.s.click_text(f"places:map-detail:{name.lower()}:{what.lower()}")

    def open(self):
        if not self.s.wait_for(lambda: any(c["name"] == "map-detail-button" for c in self.map()["controls"]), 10):
            return False
        if not self.detail():
            self.s.click_text("places:map-detail-button")
        return self.s.wait_for(lambda: self.detail().get("loaded"), 10)


def clean(s):
    """Whatever an earlier run left: stopped, discarded, removed."""
    st = lambda: s.pg.evaluate("async () => (await fetch('api/photos/map')).json()").get("detail")
    for _ in range(20):
        d = st()
        if not d:
            return  # a version without Map detail
        j = d.get("job")
        here = [r for r in d["rows"] if r.get("here")]
        if j:
            s.pg.evaluate(POST, ["stop" if j["running"] else "discard", j["id"]])
        elif here:
            s.pg.evaluate(POST, ["remove", here[0]["id"]])
        else:
            return
        time.sleep(0.5)


def run(s, bob, b, base):
    ctl(base, "down=0"); ctl(base, "rate=20000000")
    clean(s)
    p, q = Page(s), Page(bob, pictures=False)
    if not check(p.open(), f"{b}: the round button opens Map detail"):
        return
    check(s.wait_for(lambda: p.buttons("Towns") == ["Download"] and p.buttons("Villages") == ["Download"], 5) and p.row("Cities").get("in_use"), f"{b}: Cities is in use, two maps to download")
    time.sleep(1); s.shot(f"{b}-1-places")
    r = next(c["rect"] for c in p.map()["controls"] if c["name"] == "map-detail-panel")
    before = (p.map()["centre"], p.map()["zoom"])
    s.click_xy(r[0] + 40, r[1] + 20); s.pg.mouse.wheel(0, -200); time.sleep(0.5)
    check((p.map()["centre"], p.map()["zoom"]) == before, f"{b}: a click and the wheel on it don't move the map")
    s.key("Escape")
    check(not p.detail() and s.snapshot("home.photos.on") is not False, f"{b}: Escape closes it")
    p.open()

    p.press("Towns", "Download")
    check(s.wait_for(lambda: p.buttons("Towns") == ["Stop"] and p.row("Towns").get("progress"), 10), f"{b}: Towns downloads: {p.row('Towns').get('progress')}")
    check(p.buttons("Villages") == [], f"{b}: no second download at the same time")
    s.wait_for(lambda: "MB of" in (p.row("Towns").get("progress") or "") and ": 0 " not in p.row("Towns")["progress"], 10); time.sleep(2)
    s.shot(f"{b}-2-downloading")
    p.press("Towns", "Stop")
    check(s.wait_for(lambda: p.buttons("Towns") == ["Continue", "Discard"], 10) and "is kept" in (p.row("Towns").get("problem") or ""), f"{b}: stopped: {p.row('Towns').get('problem')}")
    s.shot(f"{b}-3-stopped")
    asked = ctl(base, "rate=0")
    p.press("Towns", "Continue")
    check(s.wait_for(lambda: p.row("Towns").get("in_use"), 60), f"{b}: Towns is in use")
    got = ctl(base, "rate=0") - asked
    check(0 < got < 11, f"{b}: Continue fetched only the {got} of 11 parts that were missing")
    check(s.wait_for(lambda: p.fine().get("level") == 8, 5), f"{b}: the map in Places changed by itself")
    check(s.wait_for(lambda: p.fine()["shown"] == p.fine()["wanted"] > 0, 30), f"{b}: and is filled with the new pieces")
    s.shot(f"{b}-4-towns")
    check(bob.wait_for(lambda: q.fine().get("level") == 8, 75), f"{b}: bob's map follows, though he touches nothing")

    ctl(base, "rate=60000000")
    p.press("Villages", "Download")
    s.wait_for(lambda: "MB of" in (p.row("Villages").get("progress") or "") and ": 0 " not in p.row("Villages")["progress"], 10); time.sleep(3)
    check(p.fine().get("level") == 8, f"{b}: Towns stays in use meanwhile")
    ctl(base, "down=1")
    check(s.wait_for(lambda: p.buttons("Villages") == ["Continue", "Discard"], 60) and "The download stopped:" in (p.row("Villages").get("problem") or ""), f"{b}: {p.row('Villages').get('problem')}")
    s.shot(f"{b}-5-failed")
    ctl(base, "down=0"); ctl(base, "rate=0")
    p.press("Villages", "Continue")
    check(s.wait_for(lambda: p.row("Villages").get("in_use"), 180), f"{b}: Villages is in use")
    check(s.wait_for(lambda: p.row("Towns").get("sentence") == "Included in Villages." and not p.row("Towns")["buttons"], 5), f"{b}: Towns is included, no button")
    check(s.wait_for(lambda: p.fine().get("level") == 10 and p.fine()["shown"] == p.fine()["wanted"] > 0, 30), f"{b}: the map shows Villages")
    s.shot(f"{b}-6-villages")

    q.open(); bob.wait_for(lambda: q.detail().get("version"), 10)
    d = q.detail()
    check(d.get("owner") is False and not d.get("rows"), f"{b}: bob sees no sizes and no buttons")
    bob.shot(f"{b}-7-bob")
    vid = next(r["id"] for r in s.pg.evaluate("async () => (await fetch('api/photos/map')).json()")["detail"]["rows"] if r["name"] == "Villages")
    codes = [bob.pg.evaluate(POST, [w, vid]) for w in ("download", "stop", "discard", "remove")]
    check(codes == [403] * 4, f"{b}: the server refuses bob: {codes}")

    # bob's window lies in front: a click into this one first, as a person does, or it gets no keys.
    r = next(c["rect"] for c in p.map()["controls"] if c["name"] == "map-detail-panel")
    s.pg.bring_to_front(); s.click_xy(r[0] + 40, r[1] + 20); s.key("Escape")
    check(not p.detail(), f"{b}: Escape closes it after the buttons were used too")
    tg = lambda n: (s.snapshot("targets") or {}).get(n)
    sd = lambda: s.snapshot("account.mapDetail") or {}
    s.click_text("account:avatar", button=3)
    s.wait_for(lambda: tg("settings:tab:Photos"), 8); s.click_text("settings:tab:Photos")
    check(s.wait_for(lambda: sd().get("loaded") and tg("settings:map-detail"), 10), f"{b}: Settings has Map detail too")
    w, h = s.pg.viewport_size["width"], s.pg.viewport_size["height"]
    for _ in range(15):
        t = tg("settings:map-detail:villages:remove")
        if t and t[1] < h - 200:
            break
        s.pg.mouse.move(w / 2, h / 2); s.pg.mouse.wheel(0, 150); time.sleep(0.5)
    s.shot(f"{b}-8-settings")
    s.click_text("settings:map-detail:villages:remove")
    check(s.wait_for(lambda: sd().get("confirm"), 5) and p.fine().get("level") == 10, f"{b}: Remove asks first")
    s.shot(f"{b}-9-remove")
    s.click_text("settings:map-detail:remove-map:cancel")
    check(s.wait_for(lambda: not sd().get("confirm"), 5) and p.row("Villages", sd()).get("in_use"), f"{b}: Cancel changes nothing")
    s.click_text("settings:map-detail:villages:remove"); s.wait_for(lambda: sd().get("confirm"), 5)
    s.click_text("settings:map-detail:remove-map:ok")
    check(s.wait_for(lambda: p.row("Cities", sd()).get("in_use") and p.row("Towns", sd()).get("buttons") == [["Download", True]], 10), f"{b}: removed, back to Cities")
    s.key("Escape")
    check(s.wait_for(lambda: p.fine().get("level") == 6 and p.fine()["shown"] == p.fine()["wanted"] > 0, 75), f"{b}: the map in Places is Cities again")


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    if a[:1] == ["--testn"]:
        a = a[1:]
    for b in a[2:] or ["chromium", "firefox"]:
        with Session(b, testn=int(a[0]), outdir="shots", theme="dark") as s:
            s.sign_in("ada").open("drive")
            run(s, second(s, "bob"), b, "http://" + a[1])
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c45detail", shots_to=os.path.expanduser("~/.cache/starbase-shots/c45b")))
