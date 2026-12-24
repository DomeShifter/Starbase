#!/usr/bin/env python3
"""Card 561: Delete or F and then the right arrow, quickly, in the opened picture: the picture looked at is hit,
never the next one. Made-up pictures, own account, real key events (xdotool). Counts per kind of page speed; the
server is asked which picture got the star or went to the Bin. Also Delete twice, and a slow click on the Bin button
while the slideshow is due. SBK_BROWSER=chromium|firefox.
INVALID when no try had both keys in one drawn frame (nothing was tested then)."""
import io, json, os, random, subprocess, sys, time
from starbase_browser import session
NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
J = {"content-type": "application/json"}

def picture(i, big):
    from PIL import Image, ImageDraw
    w, h = (6000, 4000) if big else (900, 600)
    im = Image.effect_noise((w // 4, h // 4), 60).resize((w, h)).convert("RGB"); d = ImageDraw.Draw(im)
    d.rectangle([w * i // 40, 0, w * i // 40 + w // 6, h], fill=(20 * i % 255, 90, 200 - 7 * i))
    b = io.BytesIO(); im.save(b, "JPEG", quality=88); return b.getvalue()

with session(browser=B, verify_theme=False, fresh_user=True) as s:
    p, base = s.page, s.base; api = p.context.request
    r = api.post(f"{base}/api/folders?name=Judge"); print("folder", r.status, r.text()[:120]); FOL = r.json()["path"]
    N = 24
    for i in range(N):
        r = api.post(f"{base}/api/files?folder={FOL}&name=pic{i:02}.jpg&as_is=1", data=picture(i, i % 3 == 0), headers={"content-type": "image/jpeg"})
        if i == 0: print("upload", r.status, r.text()[:160])
    r = api.post(f"{base}/api/photos/enable?folder={s.user}"); print("enable", r.status, r.text()[:120])
    for _ in range(120):
        ph = api.get(f"{base}/api/photos?all=1&sort=taken&desc=1").json().get("photos") or []
        if sum(1 for x in ph if x.get("state") == "ready") >= N: break
        time.sleep(1)
    print("pictures ready", len(ph))
    if len(ph) < N: print("INVALID: pictures never ready"); sys.exit(3)
    p.goto(base + "/?app=photos&test", wait_until="commit"); p.wait_for_function("window.starsheets", timeout=180000)
    js = lambda e: json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.{e})"))
    def photos():
        st = js("state()"); st = st.get("ok") or st
        def find(o):
            if isinstance(o, dict):
                if "viewer" in o and "items" in o: return o
                for v in o.values():
                    f = find(v)
                    if f: return f
        return find(st) or {}
    for _ in range(60):
        if len(photos().get("items") or []) >= 12: break
        time.sleep(1)
    ps = photos(); print("page items", len(ps.get("items") or []))
    if not ps.get("items"): print("INVALID: no Photos state", json.dumps(js("state()"))[:600]); sys.exit(3)
    cdp = p.context.new_cdp_session(p) if B == "chromium" else None
    def starred(): return {x["id"] for x in api.get(f"{base}/api/photos?all=1&sort=taken&desc=1").json()["photos"] if x.get("starred")}
    # Real keys from the system (xdotool): the second never waits for the page to have handled the first.
    p.evaluate("""() => { window.__k = []; window.__f = 0; const r = () => { window.__f++; requestAnimationFrame(r); }; requestAnimationFrame(r);
        document.addEventListener('keydown', e => window.__k.push([e.key, window.__f, Math.round(performance.now()), e.isTrusted]), true); }""")
    def fast(key, gap, busy, then="Right"):
        p.evaluate("() => { window.__k = []; }")
        if busy: p.evaluate("() => { setTimeout(() => { const t = performance.now(); while (performance.now() - t < 500); }, 60) }"); time.sleep(0.12)
        subprocess.run(["xdotool", "key", "--delay", str(int(gap * 1000)), key, then], check=True); time.sleep(0.5)
        KEYS.append(p.evaluate("() => window.__k"))
    KEYS = []
    js("run('home:photos:open', {index: 1})"); time.sleep(1); subprocess.run(["xdotool", "mousemove", "600", "980", "click", "1"]); time.sleep(0.5)  # focus: the black edge of the open picture
    fast("i", 0.5, False); print("focus check, keys that arrived:", KEYS[-1]); subprocess.run(["xdotool", "key", "i"]); KEYS.clear(); time.sleep(0.5)
    def trial(speed, gap):
        """F then Right; back to the truth from the server."""
        js("run('home:photos:open', {index: 3})"); time.sleep(0.7)
        v = photos().get("viewer") or {}
        want, before = v.get("id"), starred()
        if not want: return None
        fast("f", gap, speed.startswith("busy"))
        for _ in range(40):
            time.sleep(0.15); now = starred() ^ before
            if now: break
        p.keyboard.press("Escape"); time.sleep(0.2)
        return "right" if now == {want} else f"WRONG" if now else "nothing"
    bad, together = [], 0
    for speed in ["CONTROL slow fingers", "normal page", "cpu 6x slower", "cpu 20x slower", "busy half a second"]:
        if speed.startswith("cpu") and not cdp: continue
        if cdp: cdp.send("Emulation.setCPUThrottlingRate", {"rate": {"cpu 6x slower": 6, "cpu 20x slower": 20}.get(speed, 1)})
        gap = 1.0 if speed.startswith("CONTROL") else 0.06
        got = [trial(speed, gap) for _ in range(12)]
        together += sum(1 for k in KEYS if len(k) == 2 and k[0][1] == k[1][1]); bad += [f"{speed}: {g}" for g in got if g != "right"]
        print(f"561 {B} [{speed}] F, {int(gap*1000)} ms, Right: " + ", ".join(f"{k}={got.count(k)}" for k in dict.fromkeys(got)) + f" | both keys in one frame: {sum(1 for k in KEYS if len(k) == 2 and k[0][1] == k[1][1])} of {len(KEYS)}, e.g. {KEYS[-1]}", flush=True); KEYS.clear()
        if all(g == "right" for g in got): print(f"PASS [{B}] F then Right, {speed}: 12 of 12 on the picture looked at", flush=True)
        if speed.startswith("CONTROL") and got.count("right") < 12: print("INVALID: control failed", got); sys.exit(3)
    if cdp: cdp.send("Emulation.setCPUThrottlingRate", {"rate": 1})
    # Delete, for real, while the page is busy: what is in the Bin? Then the other way round.
    def listed(): return {x["id"]: x["name"] for x in api.get(f"{base}/api/photos?all=1&sort=taken&desc=1").json()["photos"]}
    for n in range(5):
        before = listed(); js("run('home:photos:open', {index: 3})"); time.sleep(1); v = photos()["viewer"]
        fast("Delete", 0.06, True); time.sleep(3)
        k, after = KEYS[-1], listed(); gone = [before[i] for i in before if i not in after]
        together += len(k) == 2 and k[0][1] == k[1][1]
        print(f"561 {B} Delete on {before.get(v.get('id'))} then Right on a busy page: gone = {gone}, keys {k}", flush=True)
        if gone != [before.get(v.get("id"))]: bad.append(f"Delete on {before.get(v.get('id'))}: gone {gone}")
        else: print(f"PASS [{B}] Delete then Right, try {n + 1}: only the picture looked at went", flush=True)
        p.keyboard.press("Escape"); time.sleep(0.5)
    # Delete twice: in one frame only the picture looked at goes; in two frames the second one was on screen.
    twice = 0
    for n in range(5):
        before = listed(); js("run('home:photos:open', {index: 3})"); time.sleep(1); v = photos()["viewer"]
        fast("Delete", 0.06, True, "Delete"); time.sleep(3)
        k, after = KEYS[-1], listed(); gone = [before[i] for i in before if i not in after]; one = len(k) == 2 and k[0][1] == k[1][1]
        twice += one; name = before.get(v.get("id"))
        print(f"561 {B} Delete twice on {name}, one frame: {one}: gone = {gone}, keys {k}", flush=True)
        if len(k) != 2 or name not in gone or len(gone) > (1 if one else 2): bad.append(f"Delete twice on {name}, one frame {one}: gone {gone}")
        else: print(f"PASS [{B}] Delete twice, try {n + 1}: no picture went unseen", flush=True)
        p.keyboard.press("Escape"); time.sleep(0.5)
    if not twice: print("INVALID: two Deletes never met in one frame"); sys.exit(3)
    # A slow click on the Bin button that is down just when the slideshow (every 3 s) is due. egui counts a press
    # over 0.8 s as no click at all, so it is held about half a second, around the moment measured first without a mouse.
    def play(): js("run('home:photos:slideshow', {every: 3, play: true})"); return time.monotonic()
    def shown(): return (photos().get("viewer") or {}).get("id")
    js("run('home:photos:open', {index: 3})"); time.sleep(1); t0, first = play(), shown()
    while shown() == first and time.monotonic() - t0 < 8: time.sleep(0.02)
    due = time.monotonic() - t0; print(f"561 {B} the slideshow moves on after {due:.2f} s", flush=True)
    if not 2.5 < due < 4.5: print("INVALID: the slideshow did not move on as expected"); sys.exit(3)
    p.keyboard.press("Escape"); time.sleep(0.3); p.keyboard.press("Escape"); time.sleep(0.5)
    around = 0
    for n in range(6):
        before = listed(); js("run('home:photos:open', {index: 3})"); time.sleep(1)
        at = (js("state()").get("ok") or {}).get("targets", {}).get("viewer:bin")
        if not at: print("INVALID: no Bin button in the state"); sys.exit(3)
        p.mouse.move(at[0], at[1]); time.sleep(0.3)
        t0 = play(); name = before.get(shown())
        time.sleep(max(0, t0 + due - 0.3 - time.monotonic())); p.mouse.down(); down = time.monotonic() - t0
        time.sleep(max(0, t0 + due + 0.2 - time.monotonic())); p.mouse.up(); up = time.monotonic() - t0; time.sleep(2)
        after = listed(); gone = [before[i] for i in before if i not in after]; ok = down < due < up and up - down < 0.75
        around += ok
        print(f"561 {B} slow click on Bin at {name}, down {down:.2f} s, up {up:.2f} s, counts: {ok}: gone = {gone}", flush=True)
        if gone != [name] if ok else gone not in ([], [name]): bad.append(f"slow click on {name}: gone {gone}")
        elif ok: print(f"PASS [{B}] slow click on Bin, try {n + 1}: the picture it began on went", flush=True)
        p.keyboard.press("Escape"); time.sleep(0.3); p.keyboard.press("Escape"); time.sleep(0.5)
    if not around: print("INVALID: no click was down while the slideshow was due"); sys.exit(3)
    s.shot("after-delete")
    print(f"561 {B}: {together} tries had both keys in one frame, {len(bad)} went wrong", bad[:6])
    if not together: print("INVALID: the keys never met in one frame"); sys.exit(3)
    if bad:
        for b in bad: print(f"FAIL [{B}] {b}")
        sys.exit(1)
