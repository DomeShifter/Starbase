#!/usr/bin/env python3
# Last updated: 2026-11-29T12:22:14Z
"""Real-input check of the Photos > Places panel (the strip that opens under the map when a
stack is clicked): three rows of small pictures, newest first, scrolls up and down with the
wheel, a click opens the viewer on that picture, the viewer pages in the same order, x closes.

Pictures with GPS: seed the `stack` set first (40 photos at one spot, so one stack fills more
than three rows):
    python3 -I testing/seed.py --url <URL> --password adapassword --set stack
Run (both browsers, one after the other):
    testing/places-strip-input.py <URL> --browser chromium
    testing/places-strip-input.py <URL> --browser firefox
Shots land in ~/.cache/starbase-shots/plc (<browser>-plc-N-*)."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

FOLDER = "ada/seed-stack"


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/plc-strip", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/plc")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    p = f"{br}-plc"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    def m(): return S.snapshot("home.photos.map") or {}
    def wheel(x, y, clicks, button):
        S._at(x, y)
        for _ in range(clicks): subprocess.run(["xdotool", "click", str(button)], check=True); time.sleep(0.15)
        time.sleep(1.2)

    S = ui.Session(br, base=base); S.sign_in("ada")
    S.open("drive"); S.hook("home:folder", path=FOLDER); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="places"); time.sleep(3)
    # Town scale over the seeded spot: the 40 pictures are one stack (the map may open zoomed
    # right in on them, where each stands alone).
    S.hook("home:photos:map", list=False, lat=53.9599, lon=-1.0873, zoom=10); time.sleep(2)
    ok = S.wait_for(lambda: m().get("loaded") and m().get("stacks"), secs=60)
    rec("map shows stacks", ok, f"pictures={m().get('pictures')} stacks={len(m().get('stacks') or [])}")
    if not ok:
        print("RESULT FAIL (no stacks: was the stack set seeded?)"); sys.exit(1)

    # The biggest stack on screen; its rect comes from the app, never a guessed spot.
    stacks = m()["stacks"]; big = max(stacks, key=lambda s: s["count"]); n = big["count"]
    rec("a stack with more than three rows' worth", n >= 30, f"count={n}")
    view = m()["view"]
    x, y, w, h = big["rect"]; S.click_xy(x + w / 2, y + h / 2); time.sleep(1.5)
    st = S.wait_for(lambda: m() if m().get("open") else None, secs=10) or {}
    rec("click on the stack opens the panel", st.get("open") == n, f"open={st.get('open')}")
    S.shot(f"{p}-1-open")

    # Panel keeps its size: the bottom half of the map.
    body = st.get("strip_body") or [0, 0, 0, 0]
    rec("panel is still about half the map", abs((view[1] + view[3]) - (body[1] + body[3])) < 16 and 0.35 * view[3] < body[3] < 0.5 * view[3], f"view_h={view[3]} body_h={body[3]}")
    # Three rows fit: three row heights + two gaps = the picture area.
    rh = st.get("strip_row_h") or 0
    rec("three rows fit the panel", abs(3 * rh + 2 * 6 - body[3]) < 1.5, f"row_h={rh} body_h={body[3]}")
    tops = sorted({round(r[1]) for r in st.get("strip") or []})
    rec("three rows of pictures on screen", len(tops) == 3, f"row tops={tops}")
    rec("pictures are small (about a third of the panel)", all(r[3] <= rh + 0.5 for r in st["strip"]) and rh < body[3] / 2.9, f"n_on_screen={len(st['strip'])}")
    rec("more rows than fit, so it scrolls", (st.get("strip_rows") or 0) > 3 and st["strip_total"] > body[3], f"rows={st.get('strip_rows')}")

    # Newest first: compare every neighbour pair of the whole stack (taken dates are ISO text).
    order = [o.get("taken") or "" for o in st.get("strip_order") or []]
    rec("newest first", len(order) == n and all(order) and all(order[i] >= order[i + 1] for i in range(len(order) - 1)), f"compared={max(len(order) - 1, 0)} first={order[:1]} last={order[-1:]}")

    # Real wheel over the panel scrolls it up and down; the map must not zoom.
    cx, cy = body[0] + body[2] / 2, body[1] + body[3] / 2
    zoom0 = m()["zoom"]
    wheel(cx, cy, 4, 5)
    down = m()
    rec("wheel down scrolls the panel", down["strip_scroll"] > st["strip_scroll"] + 20 and (down.get("strip_first") or 0) > 0, f"scroll={down['strip_scroll']} first={down.get('strip_first')}")
    rec("the map did not zoom", abs(down["zoom"] - zoom0) < 1e-3, f"{zoom0} -> {down['zoom']}")
    S.shot(f"{p}-2-scrolled")
    wheel(cx, cy, 12, 4)
    up = m()
    rec("wheel up returns to the top", up["strip_scroll"] < 1 and up.get("strip_first") == 0, f"scroll={up['strip_scroll']}")

    # Scroll again, then click a picture that is on screen: the viewer opens on that very picture.
    wheel(cx, cy, 3, 5)
    k = (m().get("strip_first") or 0) + 2
    names = [o["name"] for o in m()["strip_order"]]
    S.click_text(f"places-strip-pic-{k}"); time.sleep(2.5)
    v = S.wait_for(lambda: S.snapshot("home.photos.viewer"), secs=15) or {}
    shown = S.snapshot("home.photos.viewer.name") or v.get("name")
    rec("click opens that picture in the viewer", v.get("index") == k and (shown is None or shown == names[k]), f"k={k} viewer index={v.get('index')} name={shown} want={names[k]}")
    S.shot(f"{p}-3-viewer")
    S.key("Right"); time.sleep(1.5)
    v2 = S.snapshot("home.photos.viewer") or {}
    rec("the viewer pages in the panel's order", v2.get("index") == k + 1, f"index={v2.get('index')}")
    S.key("Escape"); time.sleep(1.5)
    rec("back on the map with the panel still open", S.snapshot("home.photos.viewer") is None and m().get("open") == n)

    # x closes the panel.
    S.click_text("places-strip-close"); time.sleep(1.5)
    rec("x closes the panel", m().get("open") is None and not m().get("strip"))
    S.shot(f"{p}-4-closed")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
