"""J16 smoke: Photos (dark) -> open a picture -> next/previous with the arrow keys and the wheel -> info panel -> Esc back
to the grid. The picture id comes from the test hook after every step."""
import os, tempfile, time
import fixtures
from steps import check, api, q

JOURNEY = {"id": "J16", "app": "Photos viewer", "smoke": True}
# What the test server must have (checked by journeys/run.py before anything runs; a mismatch is INVALID, never RED)
NEEDS = {"users": ["ada"]}


def run(s):
    # setup: sign in, a run-unique folder, 6 pictures uploaded. A failure here is INVALID (test broken), not a product RED.
    with s.setup("J16 setup"):
        s.sign_in("ada")
        folder = s.new_folder("J16-pics")
        tmp = tempfile.mkdtemp(prefix="j16-")
        names = fixtures.photos(tmp, "dates")[:6]
        for n in names:
            st, _ = api(s, "POST", f"api/files?folder={q(folder)}&name={q(n)}&as_is=1", raw=open(os.path.join(tmp, n), "rb").read())
            s.need(st < 300, f"uploaded {n}", st)
    # from here on every failed check is the product (indexing is part of Photos, so it is checked, not set up)
    api(s, "POST", "api/photos/enable?folder=" + q(folder))
    def ready():
        st, b = api(s, "GET", "api/photos?folder=" + q(folder) + "&sub=1")
        ps = (b or {}).get("photos", []); return len(ps) == len(names) and all(p["state"] == "ready" for p in ps)
    check(s.wait_for(ready, secs=90, every=2), "all pictures indexed")
    s.open("drive", path="/?test&dir=" + q(folder)); time.sleep(2)
    s.hook("home:photos", on=True); time.sleep(2)
    items = lambda: s.snapshot("home.photos.items") or []
    check(s.wait_for(lambda: len(items()) >= len(names), secs=30), "grid shows the pictures", len(items()))
    vid = lambda: (s.snapshot("home.photos.viewer") or {}).get("id")
    ids = [i.get("id") for i in items()]
    s.double_click_text("photos:tile:0")
    check(s.wait_for(vid, secs=10), "double-click opens the viewer", s.snapshot("home.photos.viewer"))
    first = vid(); check(first in ids, "viewer shows a picture of the grid")
    s.key("Right", settle=1.2); second = vid()
    check(second and second != first, "Right arrow shows the next picture", (first, second))
    s.key("Left", settle=1.2)
    check(vid() == first, "Left arrow goes back", vid())
    s.click("viewer:info", expect=lambda: "viewer:info-panel" in (s.snapshot("targets") or {}))
    info = s.snapshot("home.photos.viewer") or {}
    check(info.get("info"), "info panel open", info)
    s.shot("j16-info")
    s.click("viewer:info", expect=lambda: "viewer:info-panel" not in (s.snapshot("targets") or {}))
    # wheel zooms in the viewer (main-content smoke), then fit again
    s.click_xy(640, 450); s.pg.mouse.move(640, 450); s.pg.mouse.wheel(0, -400); time.sleep(1)
    check((s.snapshot("home.photos.viewer") or {}).get("zoom", 1) > 1, "wheel zooms the picture", s.snapshot("home.photos.viewer"))
    s.key("0", settle=0.8)
    s.key("Escape", settle=1.2)
    check(s.wait_for(lambda: not vid(), secs=8), "Esc returns to the grid", s.snapshot("home.photos.viewer"))
    check(len(items()) >= len(names), "grid still shows the pictures")
    s.shot("j16-grid")
