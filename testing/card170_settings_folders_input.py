"""Card 170 step 3 (frames S1, S2, S3), real input, Chromium + Firefox.
Settings > Photos: "Look for pictures in" (All of My files / Only these folders inside it);
picking a folder inside a listed one is refused at once (red line, main button off: S1);
picking a folder that holds a listed one warns at once (amber line, "Save and remove 1": S2);
saving it removes the smaller one, and the snackbar's Undo puts both lists back.
Smoke: click into the list, type, wheel-scroll.

    python3 testing/card170_settings_folders_input.py --testn 26
"""
import argparse, os, sys, time, urllib.parse
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

P = "settings:folders:photos-only"
FETCH = """async ([m, p, b]) => { const r = await fetch(p, {method: m, headers: {'Content-Type': 'application/json'}, body: b === null ? undefined : JSON.stringify(b)}); return [r.status, await r.json().catch(() => null)]; }"""


def check(browser, testn):
    fails = []

    def ok(name, cond, d=""):
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name}" + ("" if cond else f" ({str(d)[:300]})"), flush=True)
        if not cond:
            fails.append(name)

    with Session(browser, testn=testn) as s:
        s.sign_in("ada"); s.open("drive")
        s.pg.set_viewport_size({"width": 1280, "height": 720}); time.sleep(1.5)
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda: s.snapshot("targets") or {}  # noqa: E731
        look = lambda: s.snapshot("account.photosLook") or {}  # noqa: E731
        editor = lambda: look().get("editor") or {}  # noqa: E731
        lists = lambda: call("GET", "api/library-paths", None)[1]  # noqa: E731
        tag = f"c170{int(time.time()) % 100000}"
        for p in (tag, f"{tag}/Trip", f"{tag}/Trip/Day1"):
            call("POST", "api/folders?" + urllib.parse.urlencode({"path": f"ada/{p}"}), None)
        call("POST", "api/library-paths/photos-mode", {"mode": "only"})
        for e in lists()["photos_only"]:
            call("DELETE", f"api/library-paths/photos-only/{e['id']}", None)
        r = call("POST", "api/library-paths/photos-only", {"path": f"ada/{tag}/Trip"})
        assert r[0] == 200, r
        # API: the dry run answers like Save and writes nothing.
        r = call("POST", "api/library-paths/photos-only", {"path": f"ada/{tag}", "check": True})
        ok("dry run: 409 with the folder it would remove", r[0] == 409 and r[1]["would_remove"][0]["path"].endswith("/Trip"), r)
        ok("dry run wrote nothing", len(lists()["photos_only"]) == 1, lists())

        s.pg.reload(); s.open("drive"); time.sleep(2)
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg().get("settings:dark"), secs=8), "Settings did not open"
        s.click_text("tab:Photos")
        ok("S3: Look for pictures in, Only these chosen", s.wait_for(lambda: look().get("mode") == "only" and tg().get("settings:photos:look:all"), secs=8), look())
        s.shot(f"{browser}-s3-photos-only")

        # S1: My files › tag › Trip › Day1 is inside the listed Trip: refused before Save.
        s.click_text(f"{P}:add")
        assert s.wait_for(lambda: tg().get(f"{P}:use") and not editor().get("loading"), secs=10), "no picker"
        for name in (tag, "Trip"):
            s.click_text(f"{P}:open:{name}")
            s.wait_for(lambda: tg().get(f"{P}:browse:Day1" if name == "Trip" else f"{P}:browse:Trip"), secs=8)
        s.click_text(f"{P}:browse:Day1")
        ok("S1: refused at once, Save off", s.wait_for(lambda: (editor().get("message") or {}).get("tone") == "refused" and editor().get("main_on") is False, secs=8), editor())
        ok("S1: the sentence", (editor().get("message") or {}).get("text", "").startswith("This is already in Folders, inside "), editor())
        s.shot(f"{browser}-s1-refused")
        s.click_text(f"{P}:cancel"); time.sleep(0.6)

        # S2: My files › tag holds Trip: amber warning, Save says "Save and remove 1".
        s.click_text(f"{P}:add")
        assert s.wait_for(lambda: tg().get(f"{P}:browse:{tag}") and not editor().get("loading"), secs=10)
        s.click_text(f"{P}:browse:{tag}")
        ok("S2: warning at once", s.wait_for(lambda: (editor().get("message") or {}).get("tone") == "warning", secs=8), editor())
        ok("S2: Save and remove 1", editor().get("main") == "Save and remove 1", editor())
        s.shot(f"{browser}-s2-warning")
        s.click_text(f"{P}:use")
        ok("saved: tag listed, Trip gone", s.wait_for(lambda: [e["path"] for e in lists()["photos_only"]] == [f"ada/{tag}"], secs=8), lists())
        s.wait_for(lambda: tg().get("snackbar:action"), secs=6)
        s.click_text("snackbar:action")  # the snackbar's Undo
        ok("Undo puts Trip back and takes tag off", s.wait_for(lambda: [e["path"] for e in lists()["photos_only"]] == [f"ada/{tag}/Trip"], secs=10), lists())

        # Back to All of My files by clicking the radio.
        s.click_text("settings:photos:look:all")
        ok("All of My files saved", s.wait_for(lambda: lists()["photos_mode"] == "all", secs=8), lists().get("photos_mode"))
        # Smoke: wheel the settings list, Escape closes.
        s.pg.mouse.move(640, 400); s.pg.mouse.wheel(0, 300); time.sleep(0.5)
        s.key("Escape")
    return not fails


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, required=True); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "s170g"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-s170g", env="set -o pipefail &&", shots_to=shots))
    res = [check(b, a.testn) for b in ("chromium", "firefox")]
    print("PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)
