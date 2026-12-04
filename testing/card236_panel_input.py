#!/usr/bin/env python3
"""PR #520 check: Sharing page without row buttons + side panel (Sharing/Details/Versions tabs), light + dark.
python3 panel_check.py <base-url> [chromium firefox]"""
import json, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui
from starbase_ui import Session


def api(s, method, path, body=None, raw=None):
    data = raw if raw is not None else (json.dumps(body) if body is not None else None)
    r = s.ctx.request.fetch(s.base + "/" + path, method=method, data=data, headers={"content-type": "application/octet-stream" if raw is not None else "application/json"})
    assert r.status < 400, f"{method} {path}: {r.status} {r.text()[:200]}"
    try: return r.json()
    except Exception: return None


def files(s): return api(s, "GET", "api/files")["files"]
def tg(s): return s.snapshot("targets") or {}
def home(s, k):
    v = s.snapshot("home." + k)
    return v if v is not None else s.snapshot(k)


def step(name, ok, extra=""):
    print(f"  STEP {name}: {'PASS' if ok else 'FAIL'} {extra}", flush=True); return bool(ok)


def run(browser, base):
    tag = f"p520{int(time.time())}{browser[:2]}"
    res = {}
    for theme in ("dark", "light"):
        with Session(browser, base=base, outdir=f"shots/{browser}-{theme}", theme=theme) as s:
            s.sign_in("ada")
            a, b = f"{tag}{theme[0]}-team.txt", f"{tag}{theme[0]}-public.txt"
            for n in (a, b):
                api(s, "POST", f"api/files?name={n}&folder=ada&as_is=1", raw="hello " + n)
            ids = {f["name"]: f["id"] for f in files(s) if f["name"] in (a, b)}
            ia, ib = ids[a], ids[b]
            api(s, "POST", f"api/files/{ia}/sharing", {"people": {"bob": "edit"}, "link": "view"})
            api(s, "POST", f"api/files/{ib}/sharing", {"public": {"on": True}})
            s.open("drive")
            s.click_text("drive:sharing", settle=1.5)
            s.wait_for(lambda: home(s, "view") == "sharing" and any(r["name"] == a for r in (home(s, "sharing.rows") or [])), secs=25)
            s.shot("1-sharing-list")
            t = tg(s)
            btns = [k for k in t if k.startswith(("sharing:manage:", "sharing:stop:"))]
            res[f"{theme} 1 no row buttons"] = step("1 list, no row buttons", home(s, "view") == "sharing" and not btns and f"sharing:row:{ia}" in t, f"buttons={btns}")
            # 2. Row click opens the panel.
            s.click_text(f"sharing:row:{ia}", settle=1.5)
            s.wait_for(lambda: home(s, "panel_open") and f"sharing:stop:{ia}" in tg(s), secs=20)
            t = tg(s)
            s.shot("2-panel-sharing")
            ok2 = bool(home(s, "panel_open")) and home(s, "details_tab") == "Sharing" and f"sharing:stop:{ia}" in t and "sharing:linkoff" in t and "sharing:role:bob" in t
            s.click_text(f"sharing:stop:{ia}", settle=1)
            asked = s.wait_for(lambda: home(s, "sharing.confirm_stop") == ia, secs=10)
            s.shot("2-stop-confirm")
            s.click_text("sharing:confirm:cancel", settle=1)
            gone = s.wait_for(lambda: not home(s, "sharing.confirm_stop"), secs=10)
            sh = [f for f in files(s) if f["id"] == ia][0].get("sharing") or {}
            s.shot("2-after-cancel")
            res[f"{theme} 2 panel+confirm+cancel"] = step("2 panel, confirm, cancel", ok2 and asked and gone and sh, f"tab={home(s, 'details_tab')} sharing={json.dumps(sh)[:120]}")
            # 3. Turn off the link, then Undo.
            try: s.click_text("sharing:linkoff", settle=1.5)
            except AssertionError as e: print("  linkoff unreachable:", str(e)[:90]); s.shot("3-linkoff-offscreen")
            off = s.wait_for(lambda: ([f for f in files(s) if f["id"] == ia][0].get("sharing") or {}).get("link") in (None, "none"), secs=15)
            s.shot("3-link-off")
            undo = "message:undo" in tg(s) or "Undo" in tg(s)
            back = False
            if undo:
                s.click_text("message:undo" if "message:undo" in tg(s) else "Undo", settle=1.5)
                back = s.wait_for(lambda: ([f for f in files(s) if f["id"] == ia][0].get("sharing") or {}).get("link") == "view", secs=15)
                s.shot("3-after-undo")
            res[f"{theme} 3 link off + undo"] = step("3 turn off + undo", off and back, f"off={bool(off)} undo_button={undo} back={bool(back)}")
            # 4. Details + Versions tabs.
            t = tg(s)
            s.click_text("details tab Details", settle=1.5)
            det = s.wait_for(lambda: home(s, "details_tab") == "Details", secs=10)
            s.shot("4-details-tab")
            has_v = "details tab Versions" in tg(s)
            ver = False
            if has_v:
                s.click_text("details tab Versions", settle=1.5)
                ver = s.wait_for(lambda: home(s, "details_tab") == "Versions", secs=10)
                s.shot("4-versions-tab")
            res[f"{theme} 4 details+versions"] = step("4 details, versions", det and ver, f"tabs={[k for k in t if k.startswith('details tab')]}")
            # Public row: its panel (public link row with the red Turn off).
            s.click_text(f"sharing:row:{ib}", settle=1.5)
            s.wait_for(lambda: f"sharing:stop:{ib}" in tg(s), secs=15)
            if home(s, "details_tab") != "Sharing" and "details tab Sharing" in tg(s):
                s.click_text("details tab Sharing", settle=1.5)
            s.shot("5-public-panel")
            # main content: wheel-scroll the list, type nothing (read-only page) but Escape.
            s.pg.mouse.move(400, 400); s.pg.mouse.wheel(0, 300); time.sleep(0.5)
            # Narrow window: panel must fit, role menu + Turn off reachable.
            long_ = f"{tag}{theme[0]}-" + "a-very-long-file-name-for-the-narrow-panel-" * 2 + ".txt"
            api(s, "POST", f"api/files?name={long_}&folder=ada&as_is=1", raw="x")
            il = {f["name"]: f["id"] for f in files(s)}[long_]
            api(s, "POST", f"api/files/{il}/sharing", {"people": {"bob": "edit"}, "link": "view"})
            for w in (900, 640):
                s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
                if w == 900:
                    s.open("drive"); s.click_text("drive:sharing", settle=1.5)
                    s.wait_for(lambda: any(r["name"] == long_ for r in (home(s, "sharing.rows") or [])), secs=25)
                s.wait_for(lambda: f"sharing:row:{il}" in tg(s), secs=15)
                s.click_text(f"sharing:row:{il}", settle=1.5)
                s.wait_for(lambda: f"sharing:stop:{il}" in tg(s), secs=20)
                if home(s, "details_tab") != "Sharing" and "details tab Sharing" in tg(s):
                    s.click_text("details tab Sharing", settle=1.5)
                # The list scrolls above the pinned button: wheel it (twice) so the rows come into view.
                s.pg.mouse.move(w / 2, 620); s.pg.mouse.wheel(0, 150); time.sleep(0.4); s.pg.mouse.wheel(0, 150); time.sleep(0.8)
                t = tg(s)
                s.shot(f"6-narrow-{w}")
                for k in ("sharing:linkoff", "sharing:role:bob", f"sharing:stop:{il}"):
                    print("   ", w, k, t.get(k))
                inside = all(k in t and t[k][0] < w - 8 for k in ("sharing:linkoff", "sharing:role:bob"))
                # Targets are centre points [x, y]: a row whose centre is within 24 px of the Stop button's centre is under it.
                sy = t[f"sharing:stop:{il}"][1]
                under = [k for k in ("sharing:linkoff", "sharing:role:bob") if k in t and t[k][1] > sy - 24]
                tabs_in = all(v[0] < w - 8 for k, v in t.items() if k.startswith("details tab"))
                print("   ", w, "stop", t[f"sharing:stop:{il}"], "under", under, "tabs_in", tabs_in)
                res[f"{theme} 6 narrow {w}"] = step(f"6 narrow {w}", inside and not under and tabs_in, f"rects={ {k: t.get(k) for k in ('sharing:linkoff','sharing:role:bob')} } under={under} tabs_in={tabs_in}")
            api(s, "DELETE", f"api/files/{il}")
            s.pg.set_viewport_size({"width": 1280, "height": 800})
            for fid in (ia, ib): api(s, "DELETE", f"api/files/{fid}")
    return res


if __name__ == "__main__":
    a = sys.argv[1:]
    if "--remote" not in a:
        sys.exit(starbase_ui.ship_and_run(__file__, a, rd="/tmp/p520check", pyname="t.py",
                                          shots_to=os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/p520"))))
    a.remove("--remote")
    base, browsers = a[0], a[1:] or ["chromium", "firefox"]
    bad = 0
    for br in browsers:
        try:
            r = run(br, base)
        except Exception as e:
            import traceback; traceback.print_exc(); print(f"{br}: ERROR {e}"); bad += 1; continue
        print(f"{br}: SUMMARY " + "; ".join(f"{k}={'PASS' if v else 'FAIL'}" for k, v in r.items()))
        bad += not all(r.values())
    sys.exit(1 if bad else 0)
