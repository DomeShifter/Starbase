"""Card 170 step 3 (frames S1, S2, S3), real input, Chromium + Firefox.
Settings > Photos: "Look for pictures in" (All of My files / Only these folders inside it);
picking a folder inside a listed one is refused at once (red line on the inline card in Settings, Save off: S1);
picking a folder that holds a listed one warns at once (amber line, "Save and remove 1": S2);
saving it removes the smaller one, and the snackbar's Undo puts both lists back.
Also: Drive Settings > Folders refuses a folder inside My files; the Photos mode survives a reload; an
account saved in the old Pictures-only form opens on "Only these folders inside it". Mockup gate: frames
S1-S3 (mockup sections 12-14) beside the live dialog at 1280, 960 and 640, Drive light + dark, Photos dark.
Smoke: search the Drive list (type), click a file (selected), wheel-scroll the list (it moves).

    python3 testing/card170_settings_folders_input.py --testn 26
"""
import argparse, os, sys, time, urllib.parse
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

P = "settings:folders:photos-only"
FETCH = """async ([m, p, b]) => { const r = await fetch(p, {method: m, headers: {'Content-Type': 'application/json'}, body: b === null ? undefined : JSON.stringify(b)}); return [r.status, await r.json().catch(() => null)]; }"""


def check(browser, testn, mock):
    fails = []

    def ok(name, cond, d=""):
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name}" + ("" if cond else f" ({str(d)[:300]})"), flush=True)
        if not cond:
            fails.append(name)

    tag = f"c170{browser[:2]}{int(time.time()) % 100000}"
    for theme in ("light", "dark"):
        with Session(browser, testn=testn, theme=theme) as s:
            s.sign_in("ada"); s.open("drive")
            s.pg.set_viewport_size({"width": 1280, "height": 720}); time.sleep(1.5)
            call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
            tg = lambda: s.snapshot("targets") or {}  # noqa: E731
            look = lambda: s.snapshot("account.photosLook") or {}  # noqa: E731
            card = lambda: look().get("card") or {}  # noqa: E731
            dcard = lambda: (s.snapshot("account.folders") or {}).get("card") or {}  # noqa: E731
            lists = lambda: call("GET", "api/library-paths", None)[1]  # noqa: E731
            if theme == "light":
                for p in (tag, f"{tag}/Trip", f"{tag}/Trip/Day1", f"{tag}/Pictures"):
                    call("POST", "api/folders?" + urllib.parse.urlencode({"path": f"ada/{p.rsplit('/', 1)[0]}" if "/" in p else "ada", "name": p.rsplit("/", 1)[-1]}), None)
                for i in range(40):
                    call("POST", "api/files?" + urllib.parse.urlencode({"folder": f"ada/{tag}", "name": f"{tag}-{i:02d}.txt", "as_is": 1}), None)
            call("POST", "api/library-paths/photos-mode", {"mode": "only"})
            for e in lists()["photos_only"]:
                call("DELETE", f"api/library-paths/photos-only/{e['id']}", None)
            r = call("POST", "api/library-paths/photos-only", {"path": f"ada/{tag}/Trip"})
            assert r[0] == 200, r
            if theme == "light":
                r = call("POST", "api/library-paths/photos-only", {"path": f"ada/{tag}", "check": True})
                ok("dry run: 409 with the folder it would remove", r[0] == 409 and r[1]["would_remove"][0]["path"].endswith("/Trip"), r)
                ok("dry run wrote nothing", len(lists()["photos_only"]) == 1, lists())

            def settings(tab):
                s.pg.reload(); s.open("drive"); time.sleep(2)
                s.click_text("account:avatar", button=3)
                # The dialog's tab row (card 121 replaced the old "settings:dark" switch with Match system / Light / Dark).
                if not s.wait_for(lambda: tg().get(f"tab:{tab}"), secs=8):
                    s.shot(f"{browser}-{theme}-no-settings")
                    raise AssertionError(("Settings did not open", tab, s.pg.viewport_size, tg().get("account:avatar"),
                                          sorted(k for k in tg() if k.startswith(("account", "settings", "tab:", "dialog")))[:30]))
                s.click_text(f"tab:{tab}"); time.sleep(0.8)

            def pick(prefix, path, snap):
                if not s.wait_for(lambda: tg().get(f"{prefix}:add"), secs=15):
                    s.shot(f"{browser}-{theme}-no-add")
                    raise AssertionError((f"{prefix}:add missing", s.pg.viewport_size, [k for k in tg() if k.startswith(("tab:", "settings:folders"))][:25], s.snapshot("account.folders")))
                s.click_text(f"{prefix}:add")
                assert s.wait_for(lambda: tg().get(f"{prefix}:use") and not snap().get("loading"), secs=10), f"no picker for {prefix}"
                for name in path[:-1]:
                    s.click_text(f"{prefix}:open:{name}")
                    nxt = path[path.index(name) + 1]
                    assert s.wait_for(lambda: tg().get(f"{prefix}:browse:{nxt}"), secs=20), (f"{prefix}:browse:{nxt} missing", [k for k in tg() if prefix in k][:20])
                assert s.wait_for(lambda: tg().get(f"{prefix}:browse:{path[-1]}"), secs=20), (f"{prefix}:browse:{path[-1]} missing", [k for k in tg() if prefix in k][:20])
                s.click_text(f"{prefix}:browse:{path[-1]}"); time.sleep(0.4)
                s.click_text(f"{prefix}:use")  # the picker only chooses; Settings shows the card
                assert s.wait_for(lambda: tg().get(f"{prefix}:card") and not tg().get(f"{prefix}:use"), secs=8), "no inline card in Settings"

            for width in (1280, 960, 640):
                s.pg.set_viewport_size({"width": width, "height": 720})
                # S1 (Drive list): a folder in your own space is refused "inside My files".
                settings("Folders")
                pick("settings:folders:drive", [tag], lambda: {})
                ok(f"S1 {width}: Drive list refuses a folder inside My files", s.wait_for(lambda: dcard().get("text") == "This is already in Folders, inside My files.", secs=8), dcard())
                mk = s.shot(f"{browser}-{theme}-{width}-s1-drive")
                s.click_text("settings:folders:drive:card:cancel"); time.sleep(0.5)
                # S1 (Photos list): Day1 is inside the listed Trip: refused, Save off.
                s.click_text("tab:Photos"); time.sleep(0.8)
                pick(P, [tag, "Trip", "Day1"], lambda: {})
                ok(f"S1 {width}: refused inside an added folder, Save off", s.wait_for(lambda: card().get("tone") == "refused", secs=8), card())
                ok(f"S1 {width}: the sentence", card().get("text") == "This is already in Folders, inside Trip.", card())
                a = s.shot(f"{browser}-{theme}-{width}-s1-photos")
                before = lists()["photos_only"]
                s.click_text(f"{P}:card:save"); time.sleep(1.0)
                ok(f"S1 {width}: Save is off (a click changes nothing)", lists()["photos_only"] == before and card().get("tone") == "refused", [lists()["photos_only"], card()])
                s.click_text(f"{P}:card:cancel"); time.sleep(0.5)
                # S2: tag holds Trip: amber warning, "Save and remove 1".
                pick(P, [tag], lambda: {})
                ok(f"S2 {width}: warning at once", s.wait_for(lambda: card().get("tone") == "warning", secs=8), card())
                ok(f"S2 {width}: Save and remove 1", card().get("removes") == 1 and bool(tg().get(f"{P}:card:save")), card())
                b = s.shot(f"{browser}-{theme}-{width}-s2")
                if width == 1280:
                    sv = tg().get(f"{P}:card:save") or [0, 9999]
                    ok("S2 1280x720: the card's Save is above the fold", 0 < sv[1] and sv[1] + (sv[3] if len(sv) > 3 else 36) <= 720, sv)
                for n, live in ((0, mk), (1, b)):
                    side(s, mock, n, live, f"{browser}-{theme}-{width}-S{n + 1}-side")
                if width != 1280:
                    s.click_text(f"{P}:card:cancel"); time.sleep(0.5)
                    continue
                if theme == "dark":
                    s.click_text(f"{P}:card:cancel"); time.sleep(0.5)
                    continue
                s.click_text(f"{P}:card:save")
                ok("saved: tag listed, Trip gone", s.wait_for(lambda: [e["path"] for e in lists()["photos_only"]] == [f"ada/{tag}"], secs=8), lists())
                s.wait_for(lambda: tg().get("snackbar:action"), secs=6)
                s.click_text("snackbar:action")  # the snackbar's Undo
                ok("Undo puts Trip back and takes tag off", s.wait_for(lambda: [e["path"] for e in lists()["photos_only"]] == [f"ada/{tag}/Trip"], secs=10), lists())
                # The mode: click All, reload, still All; click Only, reload, still Only.
                for want in ("all", "only"):
                    s.click_text(f"settings:photos:look:{want}")
                    ok(f"{want} saved", s.wait_for(lambda: lists()["photos_mode"] == want, secs=8), lists().get("photos_mode"))
                    settings("Photos")
                    ok(f"{want} kept after reload", s.wait_for(lambda: look().get("mode") == want, secs=8), look())
            if theme == "light":
                # An account saved in the old single-folder form with only Pictures opens on "Only these folders".
                r = call("PUT", "api/library-roots", {"my_files": None, "photos": {"folder": f"{tag}/Pictures"}})
                ok("old Pictures-only form saved", r[0] == 200, r)
                ls = lists()
                ok("old Pictures-only form reads as only + Pictures", ls["photos_mode"] == "only" and [e["path"] for e in ls["photos_only"]] == [f"ada/{tag}/Pictures"], ls)
                settings("Photos")
                ok("old Pictures-only form shows Only these folders", s.wait_for(lambda: look().get("mode") == "only" and tg().get(f"settings:folders:photos-only:row:ada/{tag}/Pictures"), secs=8), [look().get("mode"), [k for k in tg() if "photos-only:row" in k]])
                s.shot(f"{browser}-light-pictures-only")
                call("POST", "api/library-paths/photos-mode", {"mode": "all"})
            # Photos app settings (frame S3, Photos is always dark): only at 960 in the dark pass.
            if theme == "dark":
                s.pg.set_viewport_size({"width": 960, "height": 720})
                call("POST", "api/library-paths/photos-mode", {"mode": "only"})
                s.open("drive"); time.sleep(1.5); s.hook("home:photos", on=True); time.sleep(2.5); s.hook("home:photos:enable"); time.sleep(5)
                s.click_text("account:avatar", button=3)
                assert s.wait_for(lambda: tg().get("tab:Photos"), secs=8), "Photos settings did not open"
                s.click_text("tab:Photos")
                ok("S3: Look for pictures in, Only these chosen", s.wait_for(lambda: look().get("mode") == "only" and tg().get("settings:photos:look:all"), secs=8), look())
                side(s, mock, 2, s.shot(f"{browser}-photos-960-s3"), f"{browser}-photos-960-S3-side")
                call("POST", "api/library-paths/photos-mode", {"mode": "all"})
                continue
            # Smoke (Drive main content): type in search, click a file, wheel-scroll the list.
            s.pg.set_viewport_size({"width": 1280, "height": 720}); s.pg.reload(); s.open("drive"); time.sleep(2)
            s.click_text("drive:search"); s.pg.keyboard.type(tag, delay=30)
            ok("smoke: typing reaches the search", s.wait_for(lambda: (s.snapshot("home") or {}).get("search") not in (None, "", {}), secs=10), (s.snapshot("home") or {}).get("search"))
            first = f"item:{tag}-03.txt"
            ok("smoke: search shows the files", s.wait_for(lambda: tg().get(first), secs=10), [k for k in tg() if k.startswith("item:")][:5])
            if tg().get(first):
                s.click_text(first)
                ok("smoke: click selects a file", s.wait_for(lambda: (s.snapshot("home") or {}).get("selected") == 1, secs=8), (s.snapshot("home") or {}).get("selected"))
                y0 = tg()[first][1]; s.pg.mouse.move(tg()[first][0] + 40, y0 + 10); s.pg.mouse.wheel(0, 1500); time.sleep(1.2)
                y1 = (tg().get(first) or [0, None])[1]
                ok("smoke: wheel scrolls the list", y1 != y0, (y0, y1))
    return not fails


def side(s, mock, n, live, name):
    """Mockup frame S(n+1) (mockup section 12+n, rendered in this browser at this width) beside the live shot."""
    from PIL import Image
    w = s.pg.viewport_size["width"]
    pg = s.pg.context.new_page(); pg.set_viewport_size({"width": w, "height": 720})
    pg.goto("file://" + mock)
    pg.locator(".frames").nth(11 + n).screenshot(path=f"{s.outdir}/m.png"); pg.close()
    a, b = Image.open(f"{s.outdir}/m.png").convert("RGB"), Image.open(live).convert("RGB")
    h = max(a.height, b.height); out = Image.new("RGB", (a.width + b.width + 10, h), "white")
    out.paste(a, (0, 0)); out.paste(b, (a.width + 10, 0)); out.save(f"{s.outdir}/{name}.png")



if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, required=True); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    mock = Path.home() / ".cache/mockups/card170-sidemenu/full/index.html"
    if not a.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "s170g"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-s170g", env="set -o pipefail &&", shots_to=shots, extra={"mockup.html": mock.read_bytes()}))
    res = [check(b, a.testn, str(Path(__file__).resolve().parent / "mockup.html")) for b in ("chromium", "firefox")]
    print("PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)
