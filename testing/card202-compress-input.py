#!/usr/bin/env python3
"""Card 202: big JSON replies go out compressed, files and video never do. Chromium + Firefox, real input.

Run: testing/card202-compress-input.sh (makes a short test video on the build box, then runs this through
starbase-browser-kit). Seeds 120 small pictures + the video into a new folder of the test account, then per browser:
 1. Photos > All photos loads, and the browser's own request for the full list (all=1) came back compressed
    (Content-Encoding gzip in the page's fetch, and the perf entry's transfer size < its decoded size).
 2. Mouse wheel over the pictures scrolls them (library.offset grows); smoke: click a picture, type in search.
 3. The video opens in Drive's preview with a click + Enter, plays, and a seek to 2.5 s lands and plays on;
    a Range request for it is a 206 with no Content-Encoding.
 4. A picture fetched the way the download button fetches it is byte-identical to the uploaded file.
Any missing data (no list request, no targets, no video element) is a FAIL, never a pass.
"""
import base64
import json
import os
import struct
import sys
import time
import zlib
from urllib.parse import quote

from starbase_browser import session

FAILS = []
N_PICS = 120
FOLDER = f"Card202 {int(time.time()) % 100000}"


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def png(i, w=96, h=64):
    """A small PNG with unique bytes (Photos skips identical files)."""
    r, g, b = (i * 37) % 256, (i * 91) % 256, (i * 53) % 256
    row = b"\x00" + bytes([r, g, b]) * w
    raw = row * h + bytes([i % 256, i // 256])  # trailing unique bytes inside the compressed stream
    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    ihdr = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"tEXt", f"card202 {i}".encode()) + \
        chunk(b"IDAT", zlib.compress(raw[: len(row) * h])) + chunk(b"IEND", b"")


def state(p):
    p.wait_for_function("window.starsheets", timeout=180_000)
    return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def run(p, target, **kw):
    return json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(target)},{json.dumps(kw)}))"))


def photos(p):
    return (state(p).get("home") or {}).get("photos") or {}


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v:
                return v
        except Exception:
            pass
        time.sleep(0.5)
    return None


def seed(s, clip):
    r = s.ctx.request
    mk = r.post(s.base + "/api/folders?path=claude&name=" + quote(FOLDER))
    assert mk.status in (200, 201, 409), f"make folder: {mk.status}"
    full = "claude/" + FOLDER
    ids, bodies = {}, {}
    for i in range(N_PICS):
        n, body = f"pic-{i:03d}.png", png(i)
        up = r.post(s.base + f"/api/files?folder={quote(full)}&name={n}&as_is=1", data=body,
                    headers={"content-type": "application/octet-stream"})
        assert up.status in (200, 201), f"upload {n}: {up.status}"
        ids[n], bodies[n] = up.json()["id"], body
    up = r.post(s.base + f"/api/files?folder={quote(full)}&name=clip.webm&as_is=1", data=clip,
                headers={"content-type": "application/octet-stream"})
    assert up.status in (200, 201), f"upload clip.webm: {up.status}"
    ids["clip.webm"] = up.json()["id"]
    r.post(s.base + "/api/photos/enable?folder=" + quote(full))
    ok = wait(lambda: (lambda ps: len(ps) >= N_PICS and all(x.get("state") in ("ready", "unsupported", "failed") for x in ps))(
        r.get(s.base + f"/api/photos?folder={quote(full)}&sub=1").json().get("photos", []) or []), 300)
    check(bool(ok), f"seeded {N_PICS} pictures + clip.webm and Photos indexed them")
    return full, ids, bodies


LIST_PROBE = """async () => {
  const e = performance.getEntriesByType('resource').filter(x => /\\/api\\/photos\\?.*all=1/.test(x.name)).pop();
  const r = await fetch('/api/photos?all=1', {credentials: 'same-origin'});
  const body = await r.text();
  const again = performance.getEntriesByType('resource').filter(x => /\\/api\\/photos\\?all=1$/.test(x.name)).pop();
  return {app: e ? {url: e.name, transfer: e.transferSize, encoded: e.encodedBodySize, decoded: e.decodedBodySize} : null,
          enc: r.headers.get('content-encoding'), status: r.status, len: body.length,
          probe: again ? {encoded: again.encodedBodySize, decoded: again.decodedBodySize} : null};
}"""

VIDEO = """() => { const e = document.querySelector('video');
  return e ? {t: e.currentTime, paused: e.paused, ready: e.readyState, err: e.error ? e.error.code : 0, dur: e.duration || 0} : null; }"""

RAW_PROBE = """async ([id, range]) => {
  const r = await fetch('/api/files/' + id + '/raw', {headers: range ? {Range: range} : {}});
  const b = new Uint8Array(await r.arrayBuffer());
  let s = ''; for (let i = 0; i < b.length; i++) s += String.fromCharCode(b[i]);
  return {status: r.status, enc: r.headers.get('content-encoding'), range: r.headers.get('content-range'), b64: btoa(s)};
}"""


def library(s, b):
    p = s.page
    p.set_viewport_size({"width": 1280, "height": 800})
    p.goto(s.base + "/?test", wait_until="commit")
    state(p)
    run(p, "home:photos", on=True)
    L = wait(lambda: (lambda l: l if l.get("grid") and l.get("total", 0) > 0 else None)(photos(p).get("library") or {}), 90)
    if not check(bool(L), f"{b}: All photos shows the pictures"):
        return
    # The app booted through gzip: its own index.html and .js arrived whole (a cut-off body never boots).
    boot = p.evaluate("""() => performance.getEntries().filter(e => e.entryType == 'navigation' || /\\.js(\\?|$)/.test(e.name))
        .map(e => ({ name: e.name.split('/').pop(), enc: e.encodedBodySize, dec: e.decodedBodySize }))""")
    nav = [e for e in boot if e["enc"] and e["dec"] and not e["name"].endswith(".js")]
    js = [e for e in boot if e["name"].split("?")[0].endswith(".js")]
    check(bool(js) and all(e["dec"] > 0 for e in js), f"{b}: app's own .js files arrived and booted ({js})")
    check(any(e["enc"] < e["dec"] for e in js), f"{b}: the app's .js came gzip-compressed and the app booted ({nav + js})")
    got = p.evaluate(LIST_PROBE)
    app = got.get("app")
    check(bool(app), f"{b}: the app's own all=1 list request is in the page's resource entries ({app})")
    if app:
        check(0 < app["encoded"] < app["decoded"], f"{b}: app's all=1 list came compressed ({app['encoded']} on the wire, {app['decoded']} decoded)")
    check(got.get("status") == 200 and got.get("enc") == "gzip", f"{b}: all=1 reply carries Content-Encoding gzip (got {got.get('enc')}, {got.get('len')} chars)")
    pr = got.get("probe")
    check(bool(pr) and 0 < pr["encoded"] < pr["decoded"] / 3, f"{b}: all=1 list at least 3x smaller on the wire ({pr})")
    g = L["grid"]
    s.shot(f"c202-{b}-library")
    p.mouse.move((g[0] + g[2]) / 2, (g[1] + g[3]) / 2)
    before = (photos(p).get("library") or {}).get("offset", 0)
    for _ in range(4):
        p.mouse.wheel(0, 300); time.sleep(0.15)
    after = wait(lambda: (lambda o: o if o > before + 50 else None)((photos(p).get("library") or {}).get("offset", 0)), 10)
    check(bool(after), f"{b}: wheel scrolls the pictures ({before:.0f} -> {after})")
    # All photos (timeline) has no per-tile targets (photos:tile:N is the album view): click the
    # middle of the timeline grid (photos:grid rect from the hook), which is a picture after the scroll.
    # All photos has no per-tile targets: scroll back to the top, then click just below the first day
    # heading (its tick rect comes from the hook), which is the first picture of that day.
    for _ in range(8):
        p.mouse.wheel(0, -600); time.sleep(0.15)
    wait(lambda: (photos(p).get("library") or {}).get("offset", 1) < 1 or None, 10)
    ticks = (photos(p).get("library") or {}).get("dayTicks") or []
    g = (photos(p).get("library") or {}).get("grid") or L["grid"]
    if check(bool(ticks), f"{b}: a day heading is shown to click under ({len(ticks)})"):
        tr = ticks[0]["rect"]
        p.mouse.click(float(g[0]) + 60, float(tr[3]) + 60)  # 60 px inside the first tile (tiles are >= 120 px)
        v = wait(lambda: photos(p).get("viewer"), 10)
        check(bool(v), f"{b}: smoke click on a picture opens the viewer ({v and v.get('name')})")
        p.keyboard.press("Escape"); time.sleep(0.8)
    sb = (state(p).get("targets") or {}).get("workspace:search")
    if check(bool(sb), f"{b}: search box target"):
        p.mouse.click(float(sb[0]), float(sb[1])); p.keyboard.type("pic", delay=40)
        q = wait(lambda: (lambda q: q if q and "pic" in str(q) else None)(photos(p).get("query")), 10)
        check(bool(q), f"{b}: smoke typing in the search box shows the query ({q})")
        p.keyboard.press("Escape")


def video(s, b, full, ids):
    p = s.page
    p.goto(s.base + "/?test", wait_until="commit")
    state(p)
    run(p, "home:photos", on=False); time.sleep(1)
    run(p, "home:folder", path=full)
    files = wait(lambda: (lambda fs: fs if any(f.get("name") == "clip.webm" and f.get("rect") for f in fs) else None)(
        (state(p).get("home") or {}).get("files") or []), 30)
    if not check(bool(files), f"{b}: Drive lists clip.webm with a rect"):
        return
    r = next(f["rect"] for f in files if f.get("name") == "clip.webm")
    p.mouse.click((r[0] + r[2]) / 2, (r[1] + r[3]) / 2); time.sleep(0.5)
    p.keyboard.press("Enter")
    v = wait(lambda: (lambda v: v if v and v["ready"] >= 1 else None)(p.evaluate(VIDEO)), 20)
    if not check(bool(v), f"{b}: the video opens in the preview player ({v})"):
        return
    p.evaluate("() => { const e = document.querySelector('video'); e.muted = true; e.play().catch(() => {}); }")
    played = wait(lambda: (lambda v: v if v and v["t"] > 0.3 and not v["err"] else None)(p.evaluate(VIDEO)), 12)
    check(bool(played), f"{b}: the video plays ({p.evaluate(VIDEO)})")
    p.evaluate("() => { const e = document.querySelector('video'); e.currentTime = 2.5; e.play().catch(() => {}); }")
    sought = wait(lambda: (lambda v: v if v and v["t"] > 2.7 and not v["err"] else None)(p.evaluate(VIDEO)), 12)
    check(bool(sought), f"{b}: seek to 2.5 s lands and plays on ({p.evaluate(VIDEO)})")
    s.shot(f"c202-{b}-video")
    rg = p.evaluate(RAW_PROBE, [ids["clip.webm"], "bytes=100-299"])
    check(rg["status"] == 206 and not rg["enc"] and len(base64.b64decode(rg["b64"])) == 200,
          f"{b}: video Range request is a 206, 200 bytes, not compressed ({rg['status']}, {rg['enc']}, {rg['range']})")
    p.keyboard.press("Escape")


def download(s, b, ids, bodies):
    p = s.page
    for n in ("pic-000.png", "pic-077.png"):
        got = p.evaluate(RAW_PROBE, [ids[n], None])
        same = got["status"] == 200 and base64.b64decode(got["b64"]) == bodies[n]
        check(same and not got["enc"], f"{b}: {n} download is byte-identical ({got['status']}, enc={got['enc']})")


def main():
    clip = base64.b64decode(os.environ.get("CLIP_B64") or sys.argv[1])
    assert len(clip) > 1000, "no test video given"
    for b in ("chromium", "firefox"):
        with session(browser=b) as s:
            full, ids, bodies = seed(s, clip)
            library(s, b)
            video(s, b, full, ids)
            download(s, b, ids, bodies)
    print("RESULT", "FAIL" if FAILS else "PASS", len(FAILS), flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
