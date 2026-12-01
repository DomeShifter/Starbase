#!/usr/bin/env python3
"""Real input (card 159 step A): Docs' Share uses the ONE shared Share window.
Ticks a person, checks the summary line and that the window settles (Done does not move, stays on screen), Cancel
with changes asks "Discard changes?" (Keep editing keeps the tick), Escape clears the search first, Done sends only
that change (server read back, new person = Can change), Undo puts it back. Smoke: click, type, wheel-scroll after.
Chromium + Firefox, 1280x800 / 960x720 / 640x480, light + dark (Docs follows the browser colour scheme).
    python3 testing/share-dialog-docs-input.py --testn <n> [--browser chromium|firefox] [--shots DIR]
Runs itself on CT105 (ships with starbase_ui.py). Every missing value FAILS (no silent passes)."""
import json, os, subprocess, sys, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U  # noqa: E402

if "--remote" not in sys.argv:
    a = sys.argv[1:]
    sys.exit(U.ship_and_run(os.path.abspath(__file__), a, "/tmp/s159a-in", pyname="p.py",
                            shots_to=(a[a.index("--shots") + 1] if "--shots" in a else None)))

PEOPLE = ["cy", "dee", "eve", "fay", "gus", "hal", "ivy", "jo", "kit", "lou"]  # > 8 people: the search box shows


def tg(s):
    return s.snapshot().get("targets") or {}


def dlg(s):
    return U.dig(s.snapshot(), "shell", "dialogs", "shareDialog", default=None) or {}


def api(s, method, path, body=None):
    r = s.pg.request.fetch(f"{s.base}/{path}", method=method, data=json.dumps(body) if body is not None else None,
                           headers={"content-type": "application/json"})
    try:
        return r.status, r.json()
    except Exception:
        return r.status, None


def sharing(s, fid):
    st, v = api(s, "GET", f"api/files/{fid}/sharing")
    assert st == 200 and v is not None and isinstance(v.get("people"), list), f"sharing read failed: {st} {v}"
    return {p["username"]: p.get("role") for p in v["people"] if p.get("role")}


def point(s, name):
    p = tg(s).get(name)
    assert p, f"target {name!r} missing: {sorted(k for k in tg(s) if k.startswith('share'))}"
    return [round(v) for v in p[:2]]


def typ(t):
    subprocess.run(["xdotool", "type", "--delay", "40", t], check=True); time.sleep(0.8)


def smoke(s, w, h, tag):
    s.click_xy(w // 2, int(h * 0.55), settle=1)
    before = str(s.snapshot("text") or "")
    typ("smk")
    assert s.wait_for(lambda: str(s.snapshot("text") or "") != before, 8), f"{tag} smoke typing: text unchanged"
    for _ in range(45):
        subprocess.run(["xdotool", "key", "Return"])
    time.sleep(1.5)
    def pages():
        r = U.dig(s.snapshot(), "shell", "pageRects", default=None)
        assert r, f"{tag} smoke wheel scroll: no shell.pageRects in the snapshot"
        return r
    a = pages()
    s._at(w // 2, int(h * 0.55))
    for _ in range(8):
        subprocess.run(["xdotool", "click", "4"]); time.sleep(0.2)
    time.sleep(1.5)
    assert pages() != a, f"{tag} smoke wheel scroll: page did not move (pageRects {a[0]} unchanged)"


def run(browser, size, dark):
    w, h = size
    tag = f"{browser}-{w}x{h}-{'dark' if dark else 'light'}"
    with U.Session(browser, testn=TESTN, outdir=f"shots/{tag}", theme="dark" if dark else "light") as s:
        s.sign_in("ada")
        for u in PEOPLE:  # idempotent: an existing user just answers non-200
            api(s, "POST", "api/users", {"username": u, "name": u.capitalize() + " Test", "password": u + "password1"})
        s.pg.set_viewport_size({"width": w, "height": h})
        s.open("docs", path="/docs/?new=1&test")
        s.click_xy(w // 2, int(h * 0.55)); typ("Share test 159")
        s.click_text("bar:share")  # the shared header Share button (saves first if needed)
        assert s.wait_for(lambda: dlg(s).get("loaded"), 40), f"share window did not load: {dlg(s)}"
        d = dlg(s); fid = d.get("fileId")
        assert fid, f"no fileId: {d}"
        before = sharing(s, fid)
        time.sleep(1); s.shot("1-open")
        rows = [r["user"] for r in d.get("rows") or []]
        assert rows and rows[0] == "ada", f"owner first: {rows}"
        assert d.get("you") == "ada", f"(you) needs the signed-in username: {d.get('you')}"
        assert bool(d.get("note")) == (h < 560), f"footer note only in short windows: note={d.get('note')} h={h}"
        other = [u for u in rows if u != "ada" and u not in before]
        assert other, f"nobody to add: rows={rows} before={before}"
        done0 = point(s, "share: done")
        s.click_text(f"share: tick {other[0]}")
        assert s.wait_for(lambda: dlg(s).get("summary") == "Adding 1"), f"summary after tick: {dlg(s).get('summary')}"
        time.sleep(2)  # many frames: the window must settle, never keep growing
        done1 = point(s, "share: done"); time.sleep(1.5); done2 = point(s, "share: done")
        assert done1 == done2, f"window still changing after a tick: Done {done1} -> {done2}"
        assert abs(done2[1] - done0[1]) <= 40, f"window grew after a tick: Done y {done0[1]} -> {done2[1]}"
        assert 0 <= done2[0] <= w and 0 <= done2[1] <= h, f"Done off screen after tick: {done2} in {w}x{h}"
        print(f"  {tag}: Done before tick {done0}, after {done2}", flush=True)
        s.shot("2-ticked")
        s.click_text("share: cancel")
        assert s.wait_for(lambda: dlg(s).get("discard")), f"no Discard question: {dlg(s)}"
        s.shot("3-discard")
        s.click_text("share: keep editing")
        assert s.wait_for(lambda: not dlg(s).get("discard") and dlg(s).get("summary") == "Adding 1"), f"Keep editing lost the tick: {dlg(s)}"
        assert "share: search" in tg(s), "no search box with 11 people"
        s.click_text("share: search"); typ("zz")
        assert s.wait_for(lambda: dlg(s).get("search") == "zz"), f"typing did not reach the search: {dlg(s).get('search')!r}"
        s.key("Escape")
        assert s.wait_for(lambda: dlg(s).get("search") == ""), f"Escape did not clear the search: {dlg(s).get('search')!r}"
        assert dlg(s).get("loaded"), "Escape closed the window instead of clearing the search"
        assert dlg(s).get("summary") == "Adding 1", f"tick lost after search: {dlg(s).get('summary')}"
        s.click_text("share: done")
        assert s.wait_for(lambda: not dlg(s), 20), "window still open after Done"
        after = sharing(s, fid)
        assert after.get(other[0]) == "edit", f"new person starts as Can change: {after}"
        assert {k: v for k, v in after.items() if k != other[0]} == before, f"only the change was sent: {before} -> {after}"
        assert s.wait_text("share: undo", 10), "no Undo in the message bar"
        s.shot("4-saved-message")
        s.click_text("share: undo")
        assert s.wait_for(lambda: other[0] not in sharing(s, fid), 10), "Undo did not remove the person"
        smoke(s, w, h, tag)
        s.shot("5-after")
        print(f"PASS {tag}", flush=True)


a = sys.argv[1:]
TESTN = int(a[a.index("--testn") + 1])
browsers = [a[a.index("--browser") + 1]] if "--browser" in a else ["chromium", "firefox"]
fails = []
for b in browsers:
    for size in [(1280, 800), (960, 720), (640, 480)]:
        for dark in [False, True]:
            try:
                run(b, size, dark)
            except Exception as e:  # report every combination, then fail
                fails.append(f"{b} {size} {'dark' if dark else 'light'}: {e}")
                print("FAIL", fails[-1], flush=True)
print("ALL PASS" if not fails else f"{len(fails)} FAIL", flush=True)
sys.exit(1 if fails else 0)
